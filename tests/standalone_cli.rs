use std::process::Command;

#[test]
fn standalone_reports_invalid_audio_options_before_opening_an_editor() {
    let output = Command::new(env!("CARGO_BIN_EXE_osc3-mcp-rust"))
        .arg("--period-size=bad")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Invalid --period-size"));
}

#[test]
fn standalone_help_lists_audio_options_and_exits_successfully() {
    let output = Command::new(env!("CARGO_BIN_EXE_osc3-mcp-rust"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("--period-size"));
}
