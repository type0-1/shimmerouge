//! Builds melonDS's `core` static library with CMake, then compiles the
//! headless `Platform::` implementation and the C ABI shim against it.
//!
//! Three things here are load-bearing and easy to get wrong:
//!
//! 1. **`ENABLE_OGLRENDERER=OFF`.** With the OpenGL renderer on, `core` pulls
//!    in `OpenGLSupport.cpp` -> `PlatformOGL.h`, whose fallback
//!    `#define MELONDS_GL_HEADER "\"frontend/glad/glad.h\""` expands to a
//!    header name with literal quote characters embedded in it, so the
//!    `#include` fails. Upstream never notices because the Qt/SDL frontend
//!    overrides the macro via `target_compile_definitions`; a `core`-only
//!    build is exactly the configuration that trips it. We want the software
//!    renderer anyway (headless, and a CPU framebuffer is far easier to get
//!    into a Tauri webview than a shared GL context), so switching the
//!    renderer off sidesteps the bug without patching the submodule -- which
//!    keeps `git status` on the submodule clean. If OpenGL is ever wanted,
//!    pass `-DMELONDS_GL_HEADER="frontend/glad/glad.h"` rather than relying
//!    on that fallback.
//!
//! 2. **ABI-affecting defines must match.** `JIT_ENABLED`, `GDBSTUB_ENABLED`
//!    and `OGLRENDERER_ENABLED` gate *member variables* in `NDS.h` / `ARM.h`.
//!    If `core` is compiled with one set and our shim with another, every
//!    field offset past the mismatch is wrong and the result is silent
//!    corruption rather than a link error. We therefore don't guess: after
//!    CMake configures, we read the resolved values back out of
//!    `CMakeCache.txt`. (This matters in practice -- melonDS force-disables
//!    the JIT on x86_64 macOS via `cmake_dependent_option`, so asking for it
//!    isn't the same as getting it.)
//!
//! 3. **Static link order.** Our shim depends on `core`, which depends on
//!    `teakra`; `-lcore` must therefore come before `-lteakra`.
//!
//! 4. **The macOS deployment target must match rustc's.** See
//!    [`apple_deployment_target`].

use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};

/// The minimum macOS version to compile the C++ for.
///
/// melonDS's own `CMakeLists.txt` sets `CMAKE_OSX_DEPLOYMENT_TARGET` to
/// 10.15, and leaving it there breaks the link on Apple Silicon. `ARMJIT.cpp`
/// guards `pthread_jit_write_protect_np` with
/// `__builtin_available(macOS 11.0, *)`; with a minimum of 10.15 that check
/// cannot be folded at compile time, so clang emits a call to
/// `___isPlatformVersionAtLeast`. That symbol lives in clang's compiler-rt,
/// which rustc never links -- it passes `-nodefaultlibs` and substitutes its
/// own `libcompiler_builtins`, where the symbol does not exist. The result is
/// an "Undefined symbols for architecture arm64" failure at the final link,
/// with nothing in the error pointing at the deployment target.
///
/// Raising the minimum to rustc's own (11.0 on `aarch64-apple-darwin`, which
/// is the first macOS that ran on Apple Silicon at all) lets clang fold the
/// check to a constant, so the symbol is never referenced. Nothing is lost:
/// rustc would not have produced a binary that runs on anything older.
///
/// A `MACOSX_DEPLOYMENT_TARGET` in the environment wins, because rustc honours
/// it too and the two sides have to agree.
fn apple_deployment_target(target_arch: &str) -> String {
    if let Ok(explicit) = env::var("MACOSX_DEPLOYMENT_TARGET") {
        if !explicit.trim().is_empty() {
            return explicit;
        }
    }
    match target_arch {
        "aarch64" => "11.0".to_string(),
        // rustc's default for x86_64-apple-darwin. The JIT -- and therefore
        // ARMJIT.cpp and the availability check -- is force-disabled there by
        // upstream anyway, so this is only about not emitting mismatch
        // warnings.
        _ => "10.12".to_string(),
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let melonds_dir = manifest_dir.parent().unwrap().join("melonDS");

    if !melonds_dir.join("CMakeLists.txt").exists() {
        panic!(
            "melonDS sources not found at {}.\n\
             This crate builds the vendored melonDS submodule. Initialise it with:\n\
             \n    git submodule update --init app/src-tauri/melonDS\n",
            melonds_dir.display()
        );
    }

    println!("cargo:rerun-if-changed=cpp/shim.cpp");
    println!("cargo:rerun-if-changed=cpp/shim.h");
    println!("cargo:rerun-if-changed=cpp/shim_internal.h");
    println!("cargo:rerun-if-changed=cpp/platform_headless.cpp");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", melonds_dir.join("src").display());

    let want_jit = cfg!(feature = "jit");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let apple_min = matches!(target_os.as_str(), "macos" | "ios")
        .then(|| apple_deployment_target(&target_arch));

    // ---- 1. build melonDS's core static library -------------------------
    let mut cfg = cmake::Config::new(&melonds_dir);
    cfg.build_target("core")
        // Release unconditionally: a debug-build interpreter/JIT is far too
        // slow to emulate at 60fps, and we never debug *into* melonDS itself.
        .profile("Release")
        .define("BUILD_QT_SDL", "OFF")
        .define("ENABLE_OGLRENDERER", "OFF")
        .define("ENABLE_GDBSTUB", "OFF")
        .define("ENABLE_JIT", if want_jit { "ON" } else { "OFF" })
        // Keep LTO off so the archives contain real object code; mixing
        // clang bitcode archives into a rustc link line is a needless risk.
        .define("ENABLE_LTO", "OFF")
        .define("ENABLE_LTO_RELEASE", "OFF")
        .define("USE_VCPKG", "OFF");

    // Overrides melonDS's own 10.15; see `apple_deployment_target`.
    if let Some(min) = &apple_min {
        cfg.define("CMAKE_OSX_DEPLOYMENT_TARGET", min);
    }

    let dst = cfg.build();
    let build_dir = dst.join("build");

    let core_lib_dir = build_dir.join("src");
    let teakra_lib_dir = build_dir.join("src").join("teakra").join("src");

    for (dir, name) in [(&core_lib_dir, "core"), (&teakra_lib_dir, "teakra")] {
        let lib = dir.join(format!("lib{name}.a"));
        if !lib.exists() {
            panic!(
                "expected {} after the CMake build, but it isn't there -- the \
                 melonDS build layout may have changed",
                lib.display()
            );
        }
    }

    // ---- 2. recover the resolved CMake options --------------------------
    let cache = read_cmake_cache(&build_dir.join("CMakeCache.txt"));
    let jit_enabled = cache_bool(&cache, "ENABLE_JIT");
    let gdbstub_enabled = cache_bool(&cache, "ENABLE_GDBSTUB");
    let ogl_enabled = cache_bool(&cache, "ENABLE_OGLRENDERER");

    if want_jit && !jit_enabled {
        println!(
            "cargo:warning=melonDS disabled its ARM recompiler for this target \
             (x86_64 macOS and non-x86_64/ARM64 hosts force it off); falling back \
             to the interpreter."
        );
    }
    println!("cargo:rustc-check-cfg=cfg(melonds_jit_on)");
    println!("cargo:rustc-check-cfg=cfg(melonds_jit_off)");
    println!("cargo:rustc-cfg=melonds_jit_{}", if jit_enabled { "on" } else { "off" });

    // ---- 3. compile the Platform implementation + C ABI shim ------------
    let mut cc_build = cc::Build::new();
    cc_build
        .cpp(true)
        .std("c++17")
        .file("cpp/platform_headless.cpp")
        .file("cpp/shim.cpp")
        .include("cpp")
        .include(melonds_dir.join("src"))
        // version.h is generated by CMake into the build tree.
        .include(build_dir.join("src"))
        // `core` sets -fwrapv PUBLIC; match it so signed overflow behaves the
        // same on both sides of the boundary.
        .flag_if_supported("-fwrapv")
        .warnings(false);

    // Same minimum as `core` was just built with, so the two halves of the
    // C++ don't disagree about what the platform provides.
    if let Some(min) = &apple_min {
        cc_build.flag(format!("-mmacosx-version-min={min}"));
    }

    if jit_enabled {
        cc_build.define("JIT_ENABLED", None);
    }
    if gdbstub_enabled {
        cc_build.define("GDBSTUB_ENABLED", None);
    }
    if ogl_enabled {
        cc_build.define("OGLRENDERER_ENABLED", None);
    }

    cc_build.compile("melonds_shim");

    // ---- 4. link ---------------------------------------------------------
    println!("cargo:rustc-link-search=native={}", core_lib_dir.display());
    println!("cargo:rustc-link-search=native={}", teakra_lib_dir.display());
    println!("cargo:rustc-link-lib=static=core");
    println!("cargo:rustc-link-lib=static=teakra");

    match target_os.as_str() {
        "macos" | "ios" => {
            println!("cargo:rustc-link-lib=dylib=c++");
        }
        "windows" => {
            // Mirrors core's own `target_link_libraries` on WIN32.
            for lib in ["ole32", "comctl32", "wsock32", "ws2_32"] {
                println!("cargo:rustc-link-lib=dylib={lib}");
            }
            if jit_enabled {
                println!("cargo:rustc-link-lib=dylib=onecore");
            }
            if target_env == "gnu" {
                println!("cargo:rustc-link-lib=dylib=stdc++");
            }
        }
        _ => {
            println!("cargo:rustc-link-lib=dylib=stdc++");
            println!("cargo:rustc-link-lib=dylib=pthread");
            println!("cargo:rustc-link-lib=dylib=dl");
            println!("cargo:rustc-link-lib=dylib=rt");
        }
    }

    // Re-export for downstream crates / integration tests.
    println!("cargo:include={}", manifest_dir.join("cpp").display());
    println!("cargo:core_version=1.1");
}

fn read_cmake_cache(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        // Entries look like `NAME:TYPE=VALUE`.
        let Some((lhs, value)) = line.split_once('=') else {
            continue;
        };
        let name = lhs.split(':').next().unwrap_or(lhs);
        map.insert(name.to_string(), value.to_string());
    }
    map
}

fn cache_bool(cache: &HashMap<String, String>, key: &str) -> bool {
    match cache.get(key).map(|v| v.trim().to_ascii_uppercase()) {
        Some(v) => matches!(v.as_str(), "ON" | "1" | "TRUE" | "YES" | "Y"),
        // Absent means CMake never created the option (e.g. a
        // cmake_dependent_option whose condition failed), which means off.
        None => false,
    }
}
