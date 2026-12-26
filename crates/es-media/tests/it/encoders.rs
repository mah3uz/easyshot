use es_media::{Encoder, working_encoders, working_encoders_of};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

#[test]
fn only_encoders_that_encode_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("ffmpeg");
    // Fails for NVENC, and for VA-API on every node but the second.
    let script = "#!/bin/sh\ncase \"$*\" in\n*h264_nvenc*|*first*h264_vaapi*) exit 1;;\nesac\n";
    std::fs::write(&fake, script).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let nodes = [PathBuf::from("first"), PathBuf::from("second")];
    assert_eq!(
        working_encoders_of(&fake, &nodes),
        [
            Encoder::X264,
            Encoder::VaapiH264("second".into()),
            Encoder::SvtAv1,
            Encoder::Vp9
        ]
    );
}

#[test]
fn this_machine() {
    let found = working_encoders();
    println!("working encoders: {found:?}");
    assert!(found.contains(&Encoder::X264));
}
