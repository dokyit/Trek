//! The secret managers' CLIs no package manager installs without a question, which Trek fetches
//! itself: Bitwarden Secrets Manager's `bws`, Doppler's `doppler` and Infisical's `infisical`.
//!
//! Each is one version of the maker's own release on GitHub, pinned twice: the archive against
//! the checksum its maker publishes beside it, and the program inside it, which is checked again
//! before it's run (`payments::link::pinned`). The folder it's kept in is the user's, so a
//! program the user runs could write over it; what's there then is removed, never run.

use super::Provider;
use crate::payments::link::{Checked, pinned};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use trek_i18n::{Said, said};

/// One platform's download.
#[derive(Debug, PartialEq, Eq)]
pub struct Pin {
    /// `std::env::consts::OS`.
    os: &'static str,
    /// `std::env::consts::ARCH`; empty: any.
    arch: &'static str,
    /// The archive's name in the release.
    pub archive: &'static str,
    /// The archive's SHA-256, as its maker publishes it.
    pub sha256: &'static str,
    pub size: u64,
    /// The program's own SHA-256.
    pub program_sha256: &'static str,
}

/// One maker's release.
#[derive(Debug)]
pub struct Tool {
    pub provider: Provider,
    pub version: &'static str,
    /// The release's downloads.
    pub release: &'static str,
    pub pins: &'static [Pin],
}

const fn pin(
    os: &'static str,
    arch: &'static str,
    archive: &'static str,
    sha256: &'static str,
    size: u64,
    program_sha256: &'static str,
) -> Pin {
    Pin {
        os,
        arch,
        archive,
        sha256,
        size,
        program_sha256,
    }
}

/// Checked against each release's own checksum file on 2026-12-13.
pub const TOOLS: [Tool; 3] = [
    Tool {
        provider: Provider::BitwardenSecrets,
        version: "2.1.0",
        release: "https://github.com/bitwarden/sdk-sm/releases/download/bws-v2.1.0",
        pins: &[
            pin(
                "macos",
                "",
                "bws-macos-universal-2.1.0.zip",
                "286159545c7c834d93785c5a86e91d51026a5cc9858713936f391beb1ead2524",
                12_517_787,
                "36ebc9ed5f3337ccdc98bdadcbac550f1b4fd0ed915f8c5ad03fc4a5b5d77704",
            ),
            pin(
                "linux",
                "x86_64",
                "bws-x86_64-unknown-linux-musl-2.1.0.zip",
                "f59ee150e42b82128d437087e9bac920053c6bfddcb960d20ce9386e5ac9bba6",
                5_987_311,
                "c1e62be60735e71a82699bb7286043c6cb8b525a70f838d1fc81f10bc83f40b1",
            ),
            pin(
                "linux",
                "aarch64",
                "bws-aarch64-unknown-linux-musl-2.1.0.zip",
                "eb0f1ae61d1c3b74244d2841233276e05c77e8be4da197ed90fc6248387005e1",
                5_651_025,
                "9238a8f2b6749bc9d7fcd1bf663245b55d429ab93ca0c483d4bf393421dc4637",
            ),
            pin(
                "windows",
                "x86_64",
                "bws-x86_64-pc-windows-msvc-2.1.0.zip",
                "8d6f2b51beb6f992b5b1de8b85a98bdf18de74096b724d17fa06219fc23f2bd5",
                5_677_642,
                "39fdc70fe07e7d8db597eb8f7feeb285a5b320813ec5df71302f1aba98b449f4",
            ),
            pin(
                "windows",
                "aarch64",
                "bws-aarch64-pc-windows-msvc-2.1.0.zip",
                "ba18adeb5d123481211c47c4e4d0ad6d81a6b0139150704785542fdee542e583",
                5_314_294,
                "22c8419c4497dab5e9d0a7614a0b67e2ed2e639b577a91914ebf4094c1e72398",
            ),
        ],
    },
    Tool {
        provider: Provider::Doppler,
        version: "3.77.1",
        release: "https://github.com/DopplerHQ/cli/releases/download/3.77.1",
        pins: &[
            pin(
                "macos",
                "aarch64",
                "doppler_3.77.1_macOS_arm64.tar.gz",
                "e0033d287811de122e7a353a4d548f72ff3103b3010147ce80299f28b5313df2",
                4_569_857,
                "bd339f02921779f14998631b061d247f9b4f2fbfbc800436c8431c135f870a2e",
            ),
            pin(
                "macos",
                "x86_64",
                "doppler_3.77.1_macOS_amd64.tar.gz",
                "4b43a27ec72e33b7fa187ab4f0ba4005cafd7fe7b925de79c4df696a1f15a8df",
                4_944_542,
                "a0f0c21276d95dac7972efde2d3bb4db9c096a5f7046e81733ca24bb5086d427",
            ),
            pin(
                "linux",
                "x86_64",
                "doppler_3.77.1_linux_amd64.tar.gz",
                "001f89a42629f9cb827cd86683c4c2dbf87c6299a8d6130643b98044bf5ed80a",
                5_039_594,
                "655d5e819f41495ec3b201ce749cd239d9e6de0160b3e8ef518f618bb04b8da8",
            ),
            pin(
                "linux",
                "aarch64",
                "doppler_3.77.1_linux_arm64.tar.gz",
                "a7f4be5b30295921dfe1cdc34f905cd017210ec3264a47d46e315ab09cb03e1c",
                4_548_640,
                "ead42a99602c034a3b2a3639e1d6c450a195d1cb7993abf8d60cbdbd0dd2ce2a",
            ),
            pin(
                "windows",
                "x86_64",
                "doppler_3.77.1_windows_amd64.zip",
                "d647b53549b126b9820d35e6001569aed0ddcdc788ceb7826395ca34506ef95c",
                4_976_153,
                "4a6080f2c09b6f62becbc179db0ae9a179e9069ac8e8c4316631d6346cd1d011",
            ),
            pin(
                "windows",
                "aarch64",
                "doppler_3.77.1_windows_arm64.zip",
                "b111b942df7ba58a781e42ba312f88849ce141fe36530055191229e865d2efb6",
                4_434_299,
                "2805aca41b477c658b8f775265ceebab9f0005b5572f5eedf65f69bda392d5a2",
            ),
        ],
    },
    Tool {
        provider: Provider::Infisical,
        version: "0.45.21",
        release: "https://github.com/Infisical/cli/releases/download/v0.45.21",
        pins: &[
            pin(
                "macos",
                "aarch64",
                "cli_0.45.21_darwin_arm64.tar.gz",
                "a8b15edd24f6b910af0d32fdba224ecebbb5666d30097216255f69c6fb7274ce",
                38_502_442,
                "cca54b7ae17a4fe9ba184804907d6405be4c05873723484f59b24101a6339760",
            ),
            pin(
                "macos",
                "x86_64",
                "cli_0.45.21_darwin_amd64.tar.gz",
                "1d977bfa3027d63322d6a2fc797a5b682771c4bfb04f7528e8e1710fd812a1fd",
                40_956_239,
                "f1c50240ee1ca42b90e1c3884169e7b835f9aafd7b86419cc152468e7f58acd8",
            ),
            pin(
                "linux",
                "x86_64",
                "cli_0.45.21_linux_amd64.tar.gz",
                "c3e83edb928eb6dacdd00b8ae224a4040ce652d9ba4f227829776c7243d663b4",
                40_835_535,
                "9e4f246c8bca6c1006e17cb14ed59dbdb99d8d4be09b13798e6c4f52e68db4ef",
            ),
            pin(
                "linux",
                "aarch64",
                "cli_0.45.21_linux_arm64.tar.gz",
                "c88e526e7f4169737962c407fb6d5e906a726d24e54ec29c6942e495af60ee3a",
                37_535_305,
                "6dca8f5f6326a8a7816b7f5c54b0afb17c45b5aeaf83897b299b1d27efac490d",
            ),
            pin(
                "windows",
                "x86_64",
                "cli_0.45.21_windows_amd64.zip",
                "f4bb72d7dd77706a26502206fe9a4744d978eee2600c43c825f674f8f3f6a809",
                40_478_131,
                "4271620b454b491d3470f84796eab36f3a5173ca9b3af40e49e2eee536019b1f",
            ),
            pin(
                "windows",
                "aarch64",
                "cli_0.45.21_windows_arm64.zip",
                "b6c67b4b292bab8d37ad35f23ae3e2c13ee4cba1cd5e21a9d4467007826d28e2",
                29_982_235,
                "aba73a297788dadf3143103e8361600a4d21fcc9d57985418830cffe071a2e72",
            ),
        ],
    },
];

/// What Trek downloads for `provider` on `os`/`arch`, if it's one Trek fetches itself.
pub fn pin_on(os: &str, arch: &str, provider: Provider) -> Option<(&'static Tool, &'static Pin)> {
    let tool = TOOLS.iter().find(|t| t.provider == provider)?;
    let pin = tool
        .pins
        .iter()
        .find(|p| p.os == os && (p.arch.is_empty() || p.arch == arch))?;
    Some((tool, pin))
}

fn here(provider: Provider) -> Option<(&'static Tool, &'static Pin)> {
    pin_on(std::env::consts::OS, std::env::consts::ARCH, provider)
}

fn file_name(provider: Provider) -> String {
    format!(
        "{}{}",
        provider.program().unwrap_or_default(),
        std::env::consts::EXE_SUFFIX
    )
}

/// Trek's folder for `tool`.
fn dir(tool: &Tool) -> PathBuf {
    crate::paths::data_dir()
        .join("tools")
        .join(tool.provider.program().unwrap_or_default())
        .join(tool.version)
}

/// When each was last found whole.
static CHECKED: [Checked; 3] = [const { Mutex::new(None) }; 3];

/// Whether `provider`'s CLI is one Trek downloads itself, and runs no other copy of.
pub fn ours(provider: Provider) -> bool {
    TOOLS.iter().any(|t| t.provider == provider)
}

/// Trek's own copy of `provider`'s CLI, if it's there and still the build Trek pinned; one that
/// isn't is removed.
pub fn program(provider: Provider) -> Option<PathBuf> {
    let (tool, pin) = here(provider)?;
    let path = dir(tool).join(file_name(provider));
    if !path.is_file() {
        return None;
    }
    let slot = TOOLS.iter().position(|t| t.provider == provider)?;
    match pinned(&path, pin.program_sha256, &CHECKED[slot]) {
        Ok(()) => Some(path),
        Err(why) => {
            tracing::warn!(
                "Trek's copy of {} isn't the one it downloaded ({why}), so it was removed",
                file_name(provider)
            );
            let _ = std::fs::remove_file(&path);
            None
        }
    }
}

/// Whether `path` may be handed a token now: Trek's own copy of a CLI is checked again before
/// each run, not once for several. (Any other program is the user's.)
pub(super) fn still_whole(path: &Path) -> bool {
    TOOLS
        .iter()
        .find(|t| dir(t).join(file_name(t.provider)) == path)
        .is_none_or(|t| program(t.provider).is_some())
}

/// Download `provider`'s CLI into Trek's folder. Never from a test process. Blocking, off the
/// main thread.
pub fn install(provider: Provider) -> Result<(), Said> {
    if crate::paths::isolated() {
        return Err("Nothing is downloaded from a test process.".into());
    }
    let (tool, pin) =
        here(provider).ok_or_else(|| said!("managers-err-no-download", name = provider.name()))?;
    install_into(provider, tool, pin, &dir(tool))
}

fn install_into(provider: Provider, tool: &Tool, pin: &Pin, into: &Path) -> Result<(), Said> {
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let staging = into.join(format!(".download-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let result = crate::runtime()
        .block_on(download(tool, pin, &staging.join(pin.archive)))
        .and_then(|()| unpack(provider, pin, &staging, into));
    let _ = std::fs::remove_dir_all(&staging);
    result
}

async fn download(tool: &Tool, pin: &Pin, to: &Path) -> Result<(), Said> {
    use sha2::Digest as _;
    use tokio::io::AsyncWriteExt as _;
    let name = tool.provider.name();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(900))
        .user_agent(format!("Trek/{}", crate::VERSION))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(format!("{}/{}", tool.release, pin.archive))
        .send()
        .await
        .map_err(|_| said!("managers-err-unreachable", name = name))?
        .error_for_status()
        .map_err(|e| said!("download-missing", error = e.to_string()))?;
    let mut out = tokio::fs::File::create(to)
        .await
        .map_err(|e| e.to_string())?;
    let (mut hasher, mut done) = (sha2::Sha256::new(), 0u64);
    while let Some(chunk) = resp.chunk().await.map_err(|_| said!("download-cut-off"))? {
        done += chunk.len() as u64;
        if done > pin.size {
            return Err(said!("download-larger-than-its", name = name));
        }
        hasher.update(&chunk);
        out.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    out.flush().await.map_err(|e| e.to_string())?;
    if hex::encode(hasher.finalize()) != pin.sha256 {
        return Err(said!(
            "managers-err-checksum",
            name = name,
            version = tool.version
        ));
    }
    Ok(())
}

/// Take the program alone out of the archive in `staging` and put it in `into`.
fn unpack(provider: Provider, pin: &Pin, staging: &Path, into: &Path) -> Result<(), Said> {
    let (archive, files) = (staging.join(pin.archive), staging.join("files"));
    std::fs::create_dir_all(&files).map_err(|e| e.to_string())?;
    if pin.archive.ends_with(".zip") {
        crate::registry::unpack_zip(&archive, &files)
    } else {
        crate::registry::unpack_tar(&archive, &files)
    }
    .map_err(|e| format!("{e:#}"))?;
    let name = file_name(provider);
    let program = files.join(&name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    pinned(&program, pin.program_sha256, &Mutex::new(None))
        .map_err(|_| said!("managers-err-other-program", program = &name))?;
    std::fs::rename(&program, into.join(&name)).map_err(|e| e.to_string().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_platform_trek_ships_on_has_a_pinned_download() {
        for provider in [
            Provider::BitwardenSecrets,
            Provider::Doppler,
            Provider::Infisical,
        ] {
            for (os, arch) in [
                ("macos", "aarch64"),
                ("macos", "x86_64"),
                ("linux", "x86_64"),
                ("linux", "aarch64"),
                ("windows", "x86_64"),
            ] {
                let (tool, pin) = pin_on(os, arch, provider)
                    .unwrap_or_else(|| panic!("{provider:?} on {os} {arch}"));
                assert!(pin.archive.contains(tool.version));
                assert!(tool.release.starts_with("https://github.com/"));
                for sha in [pin.sha256, pin.program_sha256] {
                    assert!(sha.len() == 64 && hex::decode(sha).is_ok(), "{sha}");
                }
            }
        }
        assert!(pin_on("macos", "aarch64", Provider::OnePassword).is_none());
    }

    /// The real downloads: `cargo test -p trek-core --lib the_real_downloads -- --ignored`.
    #[test]
    #[ignore = "downloads from GitHub"]
    fn the_real_downloads_install_and_run() {
        let dir = std::env::temp_dir().join(format!("trek-tools-{}", uuid::Uuid::new_v4()));
        for tool in &TOOLS {
            let (tool, pin) = here(tool.provider).unwrap();
            install_into(tool.provider, tool, pin, &dir).unwrap();
            let out = crate::procs::command(dir.join(file_name(tool.provider)))
                .arg("--version")
                .env("HOME", &dir)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr);
            assert!(said.contains(tool.version), "{said}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
