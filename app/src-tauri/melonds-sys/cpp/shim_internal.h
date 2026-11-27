// Glue between the headless `Platform::` implementation
// (platform_headless.cpp) and the FFI shim that owns the emulator instances
// (shim.cpp). Not part of the public C ABI -- see shim.h for that.

#ifndef SHIMMEROGUE_SHIM_INTERNAL_H
#define SHIMMEROGUE_SHIM_INTERNAL_H

#include <cstdint>

namespace melonDS::Platform
{
/// 0=Debug 1=Info 2=Warn 3=Error 4=silent. Defined in platform_headless.cpp.
void shim_set_log_level(int level);

/// Base directory used to resolve `OpenLocalFile` / `GetLocalFilePath`.
void shim_set_data_dir(const char* path);
}

namespace shimglue
{
/// Called from `Platform::SignalStop`. `userdata` is the `MdsInstance*` that
/// was handed to the NDS constructor.
void on_signal_stop(void* userdata, int reason);

/// Called from `Platform::WriteNDSSave` whenever the emulated cart's save
/// memory changes.
void on_nds_save(void* userdata, const uint8_t* savedata, uint32_t savelen,
                 uint32_t writeoffset, uint32_t writelen);
}

#endif // SHIMMEROGUE_SHIM_INTERNAL_H
