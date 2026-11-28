use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};

pub struct AudioOutput {
    producer: Producer<[f32; 2]>,
    _stream: cpal::Stream,
    sample_rate: f64,
    source_phase: f64,
}

impl AudioOutput {
    pub fn new() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no default audio output device".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|error| format!("reading audio output configuration: {error}"))?;
        let sample_rate = f64::from(supported.sample_rate().0);
        let config = supported.config();
        let channels = usize::from(config.channels);
        let (producer, consumer) = RingBuffer::new(supported.sample_rate().0 as usize / 10);

        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => {
                build_stream(&device, &config, consumer, channels, |sample| sample)?
            }
            cpal::SampleFormat::I16 => build_stream(&device, &config, consumer, channels, to_i16)?,
            cpal::SampleFormat::U16 => build_stream(&device, &config, consumer, channels, to_u16)?,
            format => return Err(format!("unsupported audio sample format: {format:?}")),
        };
        stream
            .play()
            .map_err(|error| format!("starting audio output: {error}"))?;

        Ok(AudioOutput {
            producer,
            _stream: stream,
            sample_rate,
            source_phase: 0.0,
        })
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    pub fn push_pcm(&mut self, samples: &[i16], speed: f32) {
        emit_speed_adjusted(samples, speed, &mut self.source_phase, |frame| {
            let _ = self.producer.push(frame);
        });
    }
}

fn emit_speed_adjusted(
    samples: &[i16],
    speed: f32,
    phase: &mut f64,
    mut emit: impl FnMut([f32; 2]),
) {
    if speed <= 0.0 || !speed.is_finite() {
        *phase = 0.0;
        return;
    }

    let frame_count = samples.len() / 2;
    if frame_count == 0 {
        return;
    }

    let stride = f64::from(speed.max(1.0));
    let mut position = *phase;
    while position < frame_count as f64 {
        let index = position.floor() as usize;
        let left = f32::from(samples[index * 2]) / 32768.0;
        let right = f32::from(samples[index * 2 + 1]) / 32768.0;
        emit([left, right]);
        position += stride;
    }
    *phase = position - frame_count as f64;
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: Consumer<[f32; 2]>,
    channels: usize,
    convert: fn(f32) -> T,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + 'static,
{
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _| {
                let silence = convert(0.0);
                for output_frame in output.chunks_exact_mut(channels) {
                    let [left, right] = consumer.pop().unwrap_or([0.0, 0.0]);
                    if channels == 1 {
                        output_frame[0] = convert((left + right) * 0.5);
                    } else {
                        output_frame[0] = convert(left);
                        output_frame[1] = convert(right);
                        output_frame[2..].fill(silence);
                    }
                }
                output
                    .chunks_exact_mut(channels)
                    .into_remainder()
                    .fill(silence);
            },
            |error| eprintln!("audio output stream error: {error}"),
            None,
        )
        .map_err(|error| format!("creating audio output stream: {error}"))
}

fn to_i16(sample: f32) -> i16 {
    let sample = sample.clamp(-1.0, 1.0);
    if sample <= -1.0 {
        i16::MIN
    } else {
        (sample * f32::from(i16::MAX)) as i16
    }
}

fn to_u16(sample: f32) -> u16 {
    ((sample.clamp(-1.0, 1.0) + 1.0) * 0.5 * f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::{emit_speed_adjusted, to_i16, to_u16};

    #[test]
    fn converts_float_samples_to_device_ranges() {
        assert_eq!(to_i16(-1.0), i16::MIN);
        assert_eq!(to_i16(0.0), 0);
        assert_eq!(to_i16(1.0), i16::MAX);
        assert_eq!(to_u16(-1.0), u16::MIN);
        assert_eq!(to_u16(0.0), 32767);
        assert_eq!(to_u16(1.0), u16::MAX);
    }

    #[test]
    fn fast_forward_reduces_queued_samples_in_proportion_to_speed() {
        let samples: Vec<i16> = (0..8).flat_map(|value| [value, value]).collect();
        let mut phase = 0.0;
        let mut emitted = Vec::new();

        emit_speed_adjusted(&samples, 2.0, &mut phase, |frame| emitted.push(frame));

        assert_eq!(emitted.len(), 4);
        assert_eq!(emitted[0][0], 0.0);
        assert_eq!(emitted[1][0], 2.0 / 32768.0);
        assert_eq!(emitted[2][0], 4.0 / 32768.0);
        assert_eq!(emitted[3][0], 6.0 / 32768.0);
    }

    #[test]
    fn unlimited_speed_drops_audio_instead_of_building_a_backlog() {
        let samples = [1, 1, 2, 2];
        let mut phase = 0.5;
        let mut emitted = Vec::new();

        emit_speed_adjusted(&samples, 0.0, &mut phase, |frame| emitted.push(frame));

        assert!(emitted.is_empty());
        assert_eq!(phase, 0.0);
    }
}
