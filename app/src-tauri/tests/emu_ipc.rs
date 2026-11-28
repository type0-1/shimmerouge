//! Drives the `emu_*` commands through Tauri's own IPC machinery, using the
//! mock runtime.
//!
//! The unit tests in `embedded::*` call the Rust functions directly, which
//! says nothing about the layer the Emulator window actually talks to: command
//! registration, argument deserialisation from camelCase JSON, and -- the one
//! that matters most here -- whether `emu_frame` comes back as a **raw binary
//! body** rather than a JSON array of 393,232 numbers. Getting that wrong
//! wouldn't fail to compile; it would quietly inflate every frame by about an
//! order of magnitude and only show up as a sluggish window.
//!
//! None of this needs a ROM, a GPU or a visible window, so it runs anywhere.

use tauri::Manager;
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

/// Builds an app with the real command handler and the real managed state, so
/// what is exercised is the same registration list `lib.rs` ships.
fn test_app() -> tauri::App<tauri::test::MockRuntime> {
    mock_builder()
        .manage(app_lib::embedded::EmuState::default())
        .invoke_handler(tauri::generate_handler![
            app_lib::embedded::commands::emu_status,
            app_lib::embedded::commands::emu_frame,
            app_lib::embedded::commands::emu_key,
            app_lib::embedded::commands::emu_clear_keys,
            app_lib::embedded::commands::emu_held_keys,
            app_lib::embedded::commands::emu_start,
            app_lib::embedded::commands::emu_step,
            app_lib::embedded::commands::emu_read_main_ram,
        ])
        .build(mock_context(noop_assets()))
        .expect("building the mock app")
}

/// The mock context carries no window config, so the webview the IPC goes
/// through has to be made by hand.
fn main_webview(
    app: &tauri::App<tauri::test::MockRuntime>,
) -> tauri::WebviewWindow<tauri::test::MockRuntime> {
    if let Some(w) = app.get_webview_window("main") {
        return w;
    }
    tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
        .build()
        .expect("building the mock main window")
}

fn invoke(
    app: &tauri::App<tauri::test::MockRuntime>,
    cmd: &str,
    args: serde_json::Value,
) -> Result<InvokeResponseBody, serde_json::Value> {
    let webview = main_webview(app);
    get_ipc_response(
        &webview,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().unwrap(),
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
}

fn invoke_json<T: serde::de::DeserializeOwned>(
    app: &tauri::App<tauri::test::MockRuntime>,
    cmd: &str,
    args: serde_json::Value,
) -> T {
    invoke(app, cmd, args)
        .unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
        .deserialize()
        .unwrap_or_else(|e| panic!("{cmd} returned an unexpected shape: {e}"))
}

#[test]
fn emu_status_is_reachable_and_reports_the_canvas_geometry() {
    let app = test_app();
    let status: serde_json::Value = invoke_json(&app, "emu_status", serde_json::json!({}));

    // camelCase: the serde rename has to survive the IPC boundary, or the
    // Svelte side silently reads `undefined` for every field.
    assert_eq!(status["frameWidth"], 256);
    assert_eq!(status["frameHeight"], 384);
    assert_eq!(status["alive"], false);
    assert_eq!(status["romLoaded"], false);
    assert_eq!(status["frameSeq"], 0);
}

#[test]
fn emu_frame_returns_a_raw_binary_body_not_a_json_number_array() {
    // The whole point of the chosen transport. A Vec<u8> returned as JSON
    // would be ~2MB of text per frame instead of 384KB of bytes.
    let app = test_app();
    let body =
        invoke(&app, "emu_frame", serde_json::json!({ "sinceSeq": 0 })).expect("emu_frame failed");

    let bytes = match body {
        InvokeResponseBody::Raw(b) => b,
        InvokeResponseBody::Json(j) => panic!("emu_frame returned JSON, not raw bytes: {j}"),
    };

    // With no emulator thread: a header claiming sequence 0 and no pixels.
    assert_eq!(bytes.len(), 16, "expected a bare header");
    assert_eq!(u64::from_le_bytes(bytes[0..8].try_into().unwrap()), 0);
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 256);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 384);
}

#[test]
fn key_events_round_trip_through_ipc_and_accumulate() {
    let app = test_app();

    // A press before any ROM is loaded must be accepted, not rejected: the
    // window can have focus well before `emu_start`.
    invoke(
        &app,
        "emu_key",
        serde_json::json!({ "token": "ArrowUp", "pressed": true }),
    )
    .expect("emu_key failed");
    invoke(
        &app,
        "emu_key",
        serde_json::json!({ "token": "KeyX", "pressed": true }),
    )
    .expect("emu_key failed");
    // An unbound key must be ignored rather than erroring.
    invoke(
        &app,
        "emu_key",
        serde_json::json!({ "token": "KeyP", "pressed": true }),
    )
    .expect("an unbound key should be accepted and ignored");

    let held: Vec<String> = invoke_json(&app, "emu_held_keys", serde_json::json!({}));
    assert_eq!(held, vec!["ArrowUp".to_string(), "KeyX".to_string()]);

    invoke(
        &app,
        "emu_key",
        serde_json::json!({ "token": "ArrowUp", "pressed": false }),
    )
    .expect("emu_key failed");
    let held: Vec<String> = invoke_json(&app, "emu_held_keys", serde_json::json!({}));
    assert_eq!(held, vec!["KeyX".to_string()]);

    invoke(&app, "emu_clear_keys", serde_json::json!({})).expect("emu_clear_keys failed");
    let held: Vec<String> = invoke_json(&app, "emu_held_keys", serde_json::json!({}));
    assert!(held.is_empty(), "blur must release everything");
}

#[test]
fn commands_needing_a_running_emulator_fail_with_a_readable_message() {
    let app = test_app();

    let err = invoke(&app, "emu_step", serde_json::json!({ "frames": 1 }))
        .expect_err("stepping with no emulator should fail");
    assert!(
        err.as_str()
            .unwrap_or_default()
            .contains("not been started"),
        "unhelpful error: {err}"
    );

    let err = invoke(
        &app,
        "emu_read_main_ram",
        serde_json::json!({ "addr": 0x0200_0000u32, "len": 16 }),
    )
    .expect_err("reading RAM with no emulator should fail");
    assert!(err.is_string(), "expected a string error, got {err}");
}

#[test]
fn emu_start_refuses_a_path_that_is_not_a_file_instead_of_spawning_a_thread() {
    let app = test_app();
    let err = invoke(
        &app,
        "emu_start",
        serde_json::json!({ "romPath": "/definitely/not/a/rom.nds" }),
    )
    .expect_err("a missing ROM should fail");
    assert!(
        err.as_str().unwrap_or_default().contains("not a file"),
        "unhelpful error: {err}"
    );

    // And the failure must not have left a half-started emulator behind.
    let status: serde_json::Value = invoke_json(&app, "emu_status", serde_json::json!({}));
    assert_eq!(status["alive"], false);
    assert_eq!(status["romLoaded"], false);
}

#[test]
fn main_ram_reads_are_length_checked_at_the_boundary() {
    let app = test_app();
    for len in [0u32, 5000] {
        let err = invoke(
            &app,
            "emu_read_main_ram",
            serde_json::json!({ "addr": 0x0200_0000u32, "len": len }),
        )
        .expect_err("out-of-range length should be rejected");
        assert!(
            err.as_str().unwrap_or_default().contains("out of range"),
            "len {len} gave {err}"
        );
    }
}
