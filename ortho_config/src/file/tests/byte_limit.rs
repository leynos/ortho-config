//! Per-file admission through both loaders and the direct YAML provider.

use super::{TestRoot, test_root};
use crate::{OrthoError, load_config_file, load_config_file_as_chain};
use anyhow::{Result, ensure};
use rstest::rstest;

const LIMIT: usize = 1024 * 1024;

#[rstest]
#[cfg_attr(feature = "json5", case::json("input.json", "{}"))]
#[case::toml("input.toml", "key = 1")]
#[cfg_attr(feature = "yaml", case::yaml("input.yaml", "key: 1"))]
#[cfg_attr(feature = "json5", case::json5("input.json5", "{}"))]
fn both_loaders_reject_a_valid_prefix_with_one_extra_byte(
    test_root: Result<TestRoot>,
    #[case] file: &str,
    #[case] document: &str,
) -> Result<()> {
    let root = test_root?;
    let path = root.root.join(file);
    let mut bytes = document.as_bytes().to_vec();
    bytes.resize(LIMIT, b' ');
    root.dir.write(file, &bytes)?;
    ensure!(load_config_file(&path)?.is_some(), "merged exact limit");
    ensure!(
        load_config_file_as_chain(&path)?.is_some(),
        "layered exact limit"
    );
    bytes.push(b' ');
    root.dir.write(file, &bytes)?;
    for result in [
        load_config_file(&path).map(|_| ()),
        load_config_file_as_chain(&path).map(|_| ()),
    ] {
        let error = result.expect_err("accepted oversized configuration");
        let OrthoError::File {
            path: failed,
            source,
        } = error.as_ref()
        else {
            anyhow::bail!("expected a file error, got {error}");
        };
        ensure!(failed.ends_with(file), "lost source path");
        ensure!(
            source
                .downcast_ref::<std::io::Error>()
                .is_some_and(|cause| cause.kind() == std::io::ErrorKind::FileTooLarge),
            "expected size refusal, got {error}"
        );
    }
    Ok(())
}

#[cfg(feature = "yaml")]
#[rstest]
fn standalone_yaml_checks_the_open_file(test_root: Result<TestRoot>) -> Result<()> {
    use crate::file::SaphyrYaml;
    use figment::Provider;

    let root = test_root?;
    let path = camino::Utf8PathBuf::from_path_buf(root.root.join("input.yaml"))
        .map_err(|_| anyhow::anyhow!("test root must be UTF-8"))?;
    let provider = SaphyrYaml::file(path);
    let mut bytes = b"key: 1".to_vec();
    bytes.resize(LIMIT, b' ');
    root.dir.write("input.yaml", &bytes)?;
    provider.data()?;
    bytes.push(b' ');
    root.dir.write("input.yaml", &bytes)?;
    let error = provider.data().expect_err("oversized YAML must fail");
    ensure!(error.to_string().contains("1048576") && error.to_string().contains("input.yaml"));
    Ok(())
}

#[rstest]
#[case::empty(0)]
#[case::exact(LIMIT)]
#[case::overflow(LIMIT + 1)]
#[case::much_larger(LIMIT * 8)]
fn short_reads_stop_after_the_probe(#[case] size: usize) -> Result<()> {
    use std::io::{Read, repeat};

    struct ShortReads<R>(R);
    impl<R: Read> Read for ShortReads<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.0.by_ref().take(13).read(buffer)
        }
    }
    let mut reader = ShortReads(repeat(b'x').take(size as u64));
    let result = super::super::io::read_config_text(&mut reader);
    let consumed = size as u64 - reader.0.limit();
    ensure!(
        consumed == size.min(LIMIT + 1) as u64,
        "consumed {consumed} bytes"
    );
    if size > LIMIT {
        ensure!(result.is_err_and(|e| e.kind() == std::io::ErrorKind::FileTooLarge));
    } else {
        ensure!(result?.len() == size, "lost input bytes");
    }
    Ok(())
}

#[test]
fn growing_file_is_checked_at_read_time() -> Result<()> {
    use std::io::Write;

    let mut file = tempfile::tempfile()?;
    let mut writer = file.try_clone()?;
    ensure!(file.metadata()?.len() == 0, "fixture must start empty");
    writer.write_all(&vec![b'x'; LIMIT + 1])?;
    std::io::Seek::rewind(&mut file)?;
    let result = super::super::io::read_config_text(file);
    ensure!(result.is_err_and(|e| e.kind() == std::io::ErrorKind::FileTooLarge));
    Ok(())
}

#[rstest]
fn oversized_base_names_the_inherited_file(test_root: Result<TestRoot>) -> Result<()> {
    let root = test_root?;
    root.dir.write("child.toml", b"extends = 'base.toml'")?;
    root.dir.write("base.toml", vec![b' '; LIMIT + 1])?;
    let path = root.root.join("child.toml");
    for result in [
        load_config_file(&path).map(|_| ()),
        load_config_file_as_chain(&path).map(|_| ()),
    ] {
        let error = result.expect_err("accepted oversized inherited file");
        ensure!(
            matches!(error.as_ref(), OrthoError::File { path: failed, .. } if failed.ends_with("base.toml")),
            "unexpected error {error}"
        );
    }
    Ok(())
}

#[test]
fn probe_failure_and_invalid_encoding_are_distinct() -> Result<()> {
    use super::super::io::read_config_text;
    use std::io::{Error, ErrorKind, Read, repeat};
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(Error::from(ErrorKind::PermissionDenied))
        }
    }
    let input = repeat(b'x').take(LIMIT as u64).chain(Broken);
    ensure!(read_config_text(input).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied));
    ensure!(read_config_text(&[0xff][..]).is_err_and(|e| e.kind() == ErrorKind::InvalidData));
    Ok(())
}
