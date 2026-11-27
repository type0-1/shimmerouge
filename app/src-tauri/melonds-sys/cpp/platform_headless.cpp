// Minimal headless implementation of melonDS's `Platform::` namespace.
//
// melonDS's core library declares, but does not define, the whole
// `melonDS::Platform::` surface in `src/Platform.h`; the frontend is expected
// to supply it. Upstream's reference implementation
// (`src/frontend/qt_sdl/Platform.cpp`) is wired into Qt's QFile/QDir/QThread
// and SDL's audio, so none of it is reusable here. This file provides the
// smallest implementation that lets the core boot a ROM and run frames with
// no window, no audio device, and no input device:
//
//   * file I/O            -> C stdio
//   * threads/mutex/sema  -> <thread>, <mutex>, <condition_variable>
//   * logging             -> stderr, gated by a runtime level
//   * NDS save writeback  -> handed to the owning shim instance (shim.cpp)
//   * firmware writeback  -> dropped (we always run generated firmware)
//   * camera / mic / AAC  -> stubs returning "nothing available"
//   * local multiplayer   -> stubs; Wi-Fi networking is not emulated
//   * dynamic libraries   -> unsupported (only used by the DSi DSP frontend)
//
// Every symbol reported as undefined by `nm -u libcore.a` is defined here;
// the handful of extras (Sleep/GetMSCount/...) are defined too so that future
// core versions which start calling them keep linking.

#include "Platform.h"
#include "shim_internal.h"

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <functional>
#include <mutex>
#include <string>
#include <thread>

#ifdef _WIN32
#include <direct.h>
#else
#include <sys/stat.h>
#include <unistd.h>
#endif

namespace melonDS::Platform
{

// ---------------------------------------------------------------------------
// Logging
// ---------------------------------------------------------------------------

// 0=Debug 1=Info 2=Warn 3=Error 4=off. Default: warnings and above, so a
// headless run isn't drowned in the core's per-frame chatter.
static std::atomic<int> g_log_level{2};

void shim_set_log_level(int level)
{
    g_log_level.store(level);
}

void Log(LogLevel level, const char* fmt, ...)
{
    if (static_cast<int>(level) < g_log_level.load())
        return;
    if (!fmt)
        return;

    static const char* names[] = {"DBG", "INF", "WRN", "ERR"};
    const char* name = (level >= Debug && level <= Error) ? names[level] : "???";

    char buf[2048];
    va_list args;
    va_start(args, fmt);
    vsnprintf(buf, sizeof(buf), fmt, args);
    va_end(args);

    fprintf(stderr, "[melonDS %s] %s", name, buf);
    // The core's format strings usually include their own newline; add one if
    // this message didn't.
    size_t len = strlen(buf);
    if (len == 0 || buf[len - 1] != '\n')
        fputc('\n', stderr);
}

// ---------------------------------------------------------------------------
// Local data directory (melonDS.ini, BIOS, firmware, ...)
// ---------------------------------------------------------------------------

static std::mutex g_datadir_mutex;
static std::string g_datadir = ".";

void shim_set_data_dir(const char* path)
{
    std::lock_guard<std::mutex> lock(g_datadir_mutex);
    g_datadir = (path && *path) ? path : ".";
}

std::string GetLocalFilePath(const std::string& filename)
{
    std::lock_guard<std::mutex> lock(g_datadir_mutex);
    if (filename.empty())
        return g_datadir;
    if (filename[0] == '/')
        return filename; // already absolute
    return g_datadir + "/" + filename;
}

// ---------------------------------------------------------------------------
// File I/O
// ---------------------------------------------------------------------------

// `Platform::FileHandle` is declared-but-not-defined by the core precisely so
// the frontend can pick its own representation. We use stdio.
struct FileHandle
{
    FILE* fp;
};

static const char* mode_string(FileMode mode)
{
    if (!(mode & (Read | Write)))
        return nullptr; // the core's contract requires at least one

    const bool text = (mode & Text) != 0;
    const bool append = (mode & Append) != 0;

    if (append)
        return (mode & Read) ? (text ? "a+" : "a+b") : (text ? "a" : "ab");

    if (!(mode & Write))
        return text ? "r" : "rb";

    if (!(mode & Read))
    {
        // Write-only. "Preserve" means don't truncate; stdio has no
        // write-only-no-truncate mode, so use r+ (which also allows reads --
        // harmless) and fall through to creating the file if needed.
        return (mode & Preserve) ? (text ? "r+" : "r+b") : (text ? "w" : "wb");
    }

    // Read+write.
    return (mode & Preserve) ? (text ? "r+" : "r+b") : (text ? "w+" : "w+b");
}

FileHandle* OpenFile(const std::string& path, FileMode mode)
{
    const char* modestr = mode_string(mode);
    if (!modestr)
    {
        Log(Error, "OpenFile(%s): no Read or Write flag set\n", path.c_str());
        return nullptr;
    }

    FILE* fp = fopen(path.c_str(), modestr);

    // `Preserve` maps onto "r+", which fails when the file doesn't exist yet.
    // Unless `NoCreate` was asked for, create it and retry.
    if (!fp && (mode & Write) && (mode & Preserve) && !(mode & NoCreate))
    {
        FILE* create = fopen(path.c_str(), (mode & Text) ? "a" : "ab");
        if (create)
        {
            fclose(create);
            fp = fopen(path.c_str(), modestr);
        }
    }

    if (!fp)
        return nullptr;

    auto* handle = new FileHandle{fp};
    return handle;
}

FileHandle* OpenLocalFile(const std::string& path, FileMode mode)
{
    return OpenFile(GetLocalFilePath(path), mode);
}

bool FileExists(const std::string& name)
{
    FILE* fp = fopen(name.c_str(), "rb");
    if (!fp)
        return false;
    fclose(fp);
    return true;
}

bool LocalFileExists(const std::string& name)
{
    return FileExists(GetLocalFilePath(name));
}

bool CheckFileWritable(const std::string& filepath)
{
    // Matches upstream's documented (if unfortunate) behaviour: this creates
    // the file if it isn't there.
    FILE* fp = fopen(filepath.c_str(), "ab");
    if (!fp)
        return false;
    fclose(fp);
    return true;
}

bool CheckLocalFileWritable(const std::string& filepath)
{
    return CheckFileWritable(GetLocalFilePath(filepath));
}

bool CloseFile(FileHandle* file)
{
    if (!file)
        return false;
    bool ok = true;
    if (file->fp)
        ok = (fclose(file->fp) == 0);
    delete file;
    return ok;
}

bool IsEndOfFile(FileHandle* file)
{
    return file && file->fp && feof(file->fp) != 0;
}

bool FileReadLine(char* str, int count, FileHandle* file)
{
    if (!file || !file->fp || !str || count <= 0)
        return false;
    return fgets(str, count, file->fp) != nullptr;
}

u64 FilePosition(FileHandle* file)
{
    if (!file || !file->fp)
        return 0;
    long pos = ftell(file->fp);
    return pos < 0 ? 0 : static_cast<u64>(pos);
}

bool FileSeek(FileHandle* file, s64 offset, FileSeekOrigin origin)
{
    if (!file || !file->fp)
        return false;

    int whence = SEEK_SET;
    switch (origin)
    {
    case FileSeekOrigin::Start:   whence = SEEK_SET; break;
    case FileSeekOrigin::Current: whence = SEEK_CUR; break;
    case FileSeekOrigin::End:     whence = SEEK_END; break;
    }

    return fseek(file->fp, static_cast<long>(offset), whence) == 0;
}

void FileRewind(FileHandle* file)
{
    if (file && file->fp)
        rewind(file->fp);
}

u64 FileRead(void* data, u64 size, u64 count, FileHandle* file)
{
    if (!file || !file->fp || !data)
        return 0;
    return fread(data, static_cast<size_t>(size), static_cast<size_t>(count), file->fp);
}

bool FileFlush(FileHandle* file)
{
    if (!file || !file->fp)
        return false;
    return fflush(file->fp) == 0;
}

u64 FileWrite(const void* data, u64 size, u64 count, FileHandle* file)
{
    if (!file || !file->fp || !data)
        return 0;
    return fwrite(data, static_cast<size_t>(size), static_cast<size_t>(count), file->fp);
}

u64 FileWriteFormatted(FileHandle* file, const char* fmt, ...)
{
    if (!file || !file->fp || !fmt)
        return 0;
    va_list args;
    va_start(args, fmt);
    int written = vfprintf(file->fp, fmt, args);
    va_end(args);
    return written < 0 ? 0 : static_cast<u64>(written);
}

u64 FileLength(FileHandle* file)
{
    if (!file || !file->fp)
        return 0;

    // Contract: leave the stream position where we found it.
    long saved = ftell(file->fp);
    if (saved < 0)
        return 0;
    if (fseek(file->fp, 0, SEEK_END) != 0)
        return 0;
    long len = ftell(file->fp);
    fseek(file->fp, saved, SEEK_SET);
    return len < 0 ? 0 : static_cast<u64>(len);
}

// ---------------------------------------------------------------------------
// Threads / mutexes / semaphores
// ---------------------------------------------------------------------------

struct Thread
{
    std::thread handle;
};

Thread* Thread_Create(std::function<void()> func)
{
    auto* t = new Thread();
    t->handle = std::thread(std::move(func));
    return t;
}

void Thread_Free(Thread* thread)
{
    if (!thread)
        return;
    if (thread->handle.joinable())
        thread->handle.join();
    delete thread;
}

void Thread_Wait(Thread* thread)
{
    if (thread && thread->handle.joinable())
        thread->handle.join();
}

struct Semaphore
{
    std::mutex mutex;
    std::condition_variable cv;
    int count = 0;
};

Semaphore* Semaphore_Create()
{
    return new Semaphore();
}

void Semaphore_Free(Semaphore* sema)
{
    delete sema;
}

void Semaphore_Reset(Semaphore* sema)
{
    if (!sema)
        return;
    std::lock_guard<std::mutex> lock(sema->mutex);
    sema->count = 0;
}

void Semaphore_Wait(Semaphore* sema)
{
    if (!sema)
        return;
    std::unique_lock<std::mutex> lock(sema->mutex);
    sema->cv.wait(lock, [sema] { return sema->count > 0; });
    sema->count--;
}

bool Semaphore_TryWait(Semaphore* sema, int timeout_ms)
{
    if (!sema)
        return false;
    std::unique_lock<std::mutex> lock(sema->mutex);
    if (timeout_ms <= 0)
    {
        if (sema->count <= 0)
            return false;
    }
    else if (!sema->cv.wait_for(lock, std::chrono::milliseconds(timeout_ms),
                                [sema] { return sema->count > 0; }))
    {
        return false;
    }
    sema->count--;
    return true;
}

void Semaphore_Post(Semaphore* sema, int count)
{
    if (!sema || count <= 0)
        return;
    {
        std::lock_guard<std::mutex> lock(sema->mutex);
        sema->count += count;
    }
    if (count == 1)
        sema->cv.notify_one();
    else
        sema->cv.notify_all();
}

struct Mutex
{
    std::mutex m;
};

Mutex* Mutex_Create()
{
    return new Mutex();
}

void Mutex_Free(Mutex* mutex)
{
    delete mutex;
}

void Mutex_Lock(Mutex* mutex)
{
    if (mutex)
        mutex->m.lock();
}

void Mutex_Unlock(Mutex* mutex)
{
    if (mutex)
        mutex->m.unlock();
}

bool Mutex_TryLock(Mutex* mutex)
{
    return mutex ? mutex->m.try_lock() : false;
}

void Sleep(u64 usecs)
{
    std::this_thread::sleep_for(std::chrono::microseconds(usecs));
}

u64 GetMSCount()
{
    using namespace std::chrono;
    return duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count();
}

u64 GetUSCount()
{
    using namespace std::chrono;
    return duration_cast<microseconds>(steady_clock::now().time_since_epoch()).count();
}

// ---------------------------------------------------------------------------
// Emulator lifecycle / save writeback
//
// `userdata` is whatever was handed to the NDS constructor; shim.cpp passes
// the owning `MdsInstance*`, so these can be routed per-instance.
// ---------------------------------------------------------------------------

void SignalStop(StopReason reason, void* userdata)
{
    shimglue::on_signal_stop(userdata, static_cast<int>(reason));
}

void WriteNDSSave(const u8* savedata, u32 savelen, u32 writeoffset, u32 writelen, void* userdata)
{
    shimglue::on_nds_save(userdata, savedata, savelen, writeoffset, writelen);
}

void WriteGBASave(const u8* savedata, u32 savelen, u32 writeoffset, u32 writelen, void* userdata)
{
    // No Slot-2 cart is ever inserted in this embedding.
    (void)savedata; (void)savelen; (void)writeoffset; (void)writelen; (void)userdata;
}

void WriteFirmware(const Firmware& firmware, u32 writeoffset, u32 writelen, void* userdata)
{
    // We always boot with core-generated firmware, so there's nothing on disk
    // to write back to. Writes still land in the in-memory image, which is
    // what the game actually reads.
    (void)firmware; (void)writeoffset; (void)writelen; (void)userdata;
}

void WriteDateTime(int year, int month, int day, int hour, int minute, int second, void* userdata)
{
    (void)year; (void)month; (void)day; (void)hour; (void)minute; (void)second; (void)userdata;
}

// ---------------------------------------------------------------------------
// Local multiplayer / networking: not emulated.
// ---------------------------------------------------------------------------

void MP_Begin(void* userdata) { (void)userdata; }
void MP_End(void* userdata) { (void)userdata; }

int MP_SendPacket(u8* data, int len, u64 timestamp, void* userdata)
{ (void)data; (void)len; (void)timestamp; (void)userdata; return 0; }

int MP_RecvPacket(u8* data, u64* timestamp, void* userdata)
{ (void)data; (void)timestamp; (void)userdata; return 0; }

int MP_SendCmd(u8* data, int len, u64 timestamp, void* userdata)
{ (void)data; (void)len; (void)timestamp; (void)userdata; return 0; }

int MP_SendReply(u8* data, int len, u64 timestamp, u16 aid, void* userdata)
{ (void)data; (void)len; (void)timestamp; (void)aid; (void)userdata; return 0; }

int MP_SendAck(u8* data, int len, u64 timestamp, void* userdata)
{ (void)data; (void)len; (void)timestamp; (void)userdata; return 0; }

int MP_RecvHostPacket(u8* data, u64* timestamp, void* userdata)
{ (void)data; (void)timestamp; (void)userdata; return 0; }

u16 MP_RecvReplies(u8* data, u64 timestamp, u16 aidmask, void* userdata)
{ (void)data; (void)timestamp; (void)aidmask; (void)userdata; return 0; }

int Net_SendPacket(u8* data, int len, void* userdata)
{ (void)data; (void)len; (void)userdata; return 0; }

int Net_RecvPacket(u8* data, void* userdata)
{ (void)data; (void)userdata; return 0; }

// ---------------------------------------------------------------------------
// Camera / microphone: no devices.
// ---------------------------------------------------------------------------

void Camera_Start(int num, void* userdata) { (void)num; (void)userdata; }
void Camera_Stop(int num, void* userdata) { (void)num; (void)userdata; }

void Camera_CaptureFrame(int num, u32* frame, int width, int height, bool yuv, void* userdata)
{
    (void)num; (void)yuv; (void)userdata;
    if (frame && width > 0 && height > 0)
        memset(frame, 0, static_cast<size_t>(width) * static_cast<size_t>(height) * sizeof(u32));
}

void Mic_Start(void* userdata) { (void)userdata; }
void Mic_Stop(void* userdata) { (void)userdata; }

int Mic_ReadInput(s16* data, int maxlength, void* userdata)
{
    (void)data; (void)maxlength; (void)userdata;
    return 0; // 0 samples read -> the core substitutes silence
}

// ---------------------------------------------------------------------------
// AAC decoding (DSi DSP HLE): unsupported. White 2 is a DS title, so the DSi
// DSP never comes up.
// ---------------------------------------------------------------------------

AACDecoder* AAC_Init() { return nullptr; }
void AAC_DeInit(AACDecoder* dec) { (void)dec; }

bool AAC_Configure(AACDecoder* dec, int frequency, int channels)
{ (void)dec; (void)frequency; (void)channels; return false; }

bool AAC_DecodeFrame(AACDecoder* dec, const void* input, int inputlen, void* output, int outputlen)
{ (void)dec; (void)input; (void)inputlen; (void)output; (void)outputlen; return false; }

// ---------------------------------------------------------------------------
// Slot-2 addon inputs: no addons.
// ---------------------------------------------------------------------------

bool Addon_KeyDown(KeyType type, void* userdata) { (void)type; (void)userdata; return false; }
void Addon_RumbleStart(u32 len, void* userdata) { (void)len; (void)userdata; }
void Addon_RumbleStop(void* userdata) { (void)userdata; }

float Addon_MotionQuery(MotionQueryType type, void* userdata)
{ (void)type; (void)userdata; return 0.0f; }

// ---------------------------------------------------------------------------
// Dynamic libraries: only used by frontends that hot-load codecs.
// ---------------------------------------------------------------------------

DynamicLibrary* DynamicLibrary_Load(const char* lib) { (void)lib; return nullptr; }
void DynamicLibrary_Unload(DynamicLibrary* lib) { (void)lib; }
void* DynamicLibrary_LoadFunction(DynamicLibrary* lib, const char* name)
{ (void)lib; (void)name; return nullptr; }

} // namespace melonDS::Platform
