//! Release guard for v0.7.2 (eeb86ae). Run after building larp with the release DXC.
//! Set VODKA_SHADER_REPLACE_DIR to check a staged package instead of the build tree.
//! Before building, use `-- --skip shipped_replacements` to check just the source invariants.
//! A new executable still changes the manifest identity. These checks guard the
//! formats and key inputs, not actual driver acceptance or a warm launch.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

include!("../src/retired_shaders.rs");

const SHADER: &str = include_str!("../src/shader_cache.rs");
const MANIFEST: &str = include_str!("../src/pipeline/manifest.rs");
const BLOBS: &str = include_str!("../src/pipeline/blobs.rs");
const CREATED: &str = include_str!("../src/pipeline/created.rs");
const SAMPLERS: &str = include_str!("../src/pipeline/samplers.rs");
const MAKE: &str = include_str!("../src/pipeline/make.rs");
const HOST: &str = include_str!("../src/pipeline/host.rs");

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
}

#[test]
fn disk_formats() {
    for (source, declaration) in [
        (SHADER, r#"const MAGIC: &[u8; 4] = b"VSH5";"#),
        (SHADER, "CacheKey::for_version(id, 2, &input)"),
        (
            MANIFEST,
            r#"const FILE_PREFIX: &str = "warm-manifest-v2-";"#,
        ),
        (MANIFEST, r#"const MAGIC: &[u8; 8] = b"VICMAN02";"#),
        (MANIFEST, r#"const VERSION: &[u8] = b"warm-manifest-v2";"#),
        (MANIFEST, "const IDENTITY: usize = 32;"),
        (MANIFEST, "const HEADER: usize = MAGIC.len() + IDENTITY;"),
        (MANIFEST, "const RECORD: usize = 32;"),
        (BLOBS, r#"const TAG: &[u8; 8] = b"VICBLOB1";"#),
        (BLOBS, "const HEADER: usize = 8 + 8 + 16;"),
        (CREATED, r#"const TAG: &[u8; 8] = b"VICPSOS1";"#),
        (CREATED, r#"const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";"#),
        (
            CREATED,
            r#"const STAGES: [&str; 8] = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"];"#,
        ),
        (SAMPLERS, "const GENERATION: u32 = 1;"),
        (
            HOST,
            "Version: windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_1,",
        ),
    ] {
        assert!(
            source.lines().any(|line| line.trim() == declaration),
            "changed v0.7.2 declaration: {declaration}"
        );
    }
    let key = larp_pipeline::CacheKey::for_version("shader.dxil", 2, b"v072");
    assert_eq!(
        key.to_hex(),
        "0c0ea0fe3bb6cd93cb1ae92edfbc83b044a9e31106b0912894c3b327ae465a83"
    );
}

// Conservative source snapshots. Normalize checkout line endings and frame
// inputs separately so moving bytes from one input to the next is visible.
fn pin(label: &str, inputs: impl IntoIterator<Item = impl AsRef<str>>, expected: &str) {
    let mut hash = blake3::Hasher::new();
    for input in inputs {
        let text = input.as_ref().replace("\r\n", "\n");
        hash.update(&(text.len() as u64).to_le_bytes());
        hash.update(text.as_bytes());
    }
    let actual = hash.finalize().to_hex();
    assert_eq!(actual.as_str(), expected, "{label} changed since v0.7.2");
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            paths.extend(files(&entry.path()));
        } else {
            paths.push(entry.path());
        }
    }
    paths.sort();
    paths
}

#[test]
fn translation_inputs() {
    // build() hashes both the translator and shader_cache.rs itself.
    pin(
        "translator",
        larp_shader::sources().iter().copied().chain([SHADER]),
        "aba1603635fa847a1d9eab5da26648e0e869f393133aea6599a73d11b53b8bba",
    );
    // Per-program rules are deliberately excluded from sources().
    let src = repo().join("crates/larp-shader/src/emit");
    let rules = files(&src.join("by_hash"))
        .into_iter()
        .filter(|path| {
            path.extension().is_some_and(|e| e == "rs")
                && !path.ends_with("reflection_tests.rs")
                && !path.ends_with("sun_tile_tests.rs")
        })
        .chain([src.join("sites/table.rs")])
        .map(|path| fs::read_to_string(path).unwrap());
    pin(
        "per-program rules",
        rules,
        "898772a691410a2ce5cb5b6f1a71c9db34112bf012cab12c413baccec665b071",
    );
}

// The private key builders have no single version number. Limit the snapshots
// to the relevant sections so e.g. changing the worker queue stays possible.
fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source
        .find(start)
        .unwrap_or_else(|| panic!("missing {start}"));
    source[from..]
        .split_once(end)
        .unwrap_or_else(|| panic!("missing {end} after {start}"))
        .0
        .trim_end_matches('\r')
}

#[test]
fn pipeline_keys() {
    pin(
        "warm identity",
        [
            section(MANIFEST, "impl Parts {", "fn exe_hash()"),
            section(
                include_str!("../src/shader_replace.rs"),
                "pub(crate) fn identity()",
                "fn folder()",
            ),
        ],
        "094189f202fbbfdb46989bfc2d258dd5c6ed4f1ef308f6432bfe4c5120dbb3f1",
    );
    pin(
        "pipeline keys",
        [
            section(MAKE, "pub(crate) fn key_of", "\n}"),
            section(MAKE, "fn quad_key(", "\n}"),
            section(BLOBS, "pub(crate) fn name(", "\n}"),
            section(BLOBS, "fn path_of(", "\n}"),
            section(CREATED, "const FILE:", "const STAGES:").trim(),
            section(HOST, "pub(crate) fn describe(", "#[cfg(test)]"),
        ],
        "3f88bd2a41c58cf2603f4537b4f6b412052103f0639891dc9adc1b25206f0fc0",
    );
    // Stage selection, shared SRVs and descriptor flags affect the serialized
    // root even before the first root parameter is pushed. Start at fn build(
    // because HostPipeline::new intentionally routes only the two NVIDIA
    // sun-tile compute shaders to lean=true without altering fn build or any
    // other pipeline's root signature or blob key.
    pin(
        "root signature and blob inputs",
        [
            section(HOST, "const RECTANGLES:", "pub(crate) struct Stage"),
            section(HOST, "pub(crate) fn table_srv_range_flags(", "\n}"),
            section(HOST, "fn build(", "let make = |desc:"),
            section(HOST, "fn code_bytes", "\n#[cfg(test)]"),
        ],
        "2db24ab6b9c578f2bef43044a744bf9f8885f3d6af634f52947f96402f68a82c",
    );
    // Include the conversion both to and from sampler words, as well as
    // the ordered table and the places appended to the serialized root.
    pin(
        "static sampler encoding",
        [section(SAMPLERS, "type Words =", "\n#[cfg(test)]")],
        "f99588b336a0e6b8f8b66db2048ef456994e962af844fb600fd60c07dd059fa1",
    );
    // Identical keys still miss if the host bucket or payload format moves.
    pin(
        "pipeline blob directory and payload",
        [
            section(
                BLOBS,
                "pub fn use_pipeline_cache(",
                "pub(crate) fn save_created(",
            ),
            section(BLOBS, "const TAG:", "fn hex_pair("),
        ],
        "5fd62137430a8b0d9804e5d61106493350da9db0e39b9e329d18a59fd6d8c074",
    );
}

#[test]
fn replacement_inputs() {
    // A stale build tree must not hide a source edit, addition or removal.
    let dir = repo().join("shaders/replace");
    let sources = files(&dir)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|e| e != "md"))
        .flat_map(|path| {
            [
                path.strip_prefix(&dir)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .replace('\\', "/"),
                fs::read_to_string(path).unwrap(),
            ]
        });
    // Source changes and compiler changes are reviewed independently.
    pin(
        "replacement sources",
        sources,
        "58ecdef4c056987374a82507391ec31108994b0fc3a985054c2c2421603e12cd",
    );
    let build = include_str!("../../../apps/larp/build.rs");
    pin(
        "replacement compiler settings and build logic",
        [
            section(build, "const STAGES:", "fn modified("),
            section(build, "fn compile(", "fn stage_replacements("),
            section(build, "fn replacements()", "compile_pending(jobs,"),
        ],
        "5c17a95863adf11c389215bb47415e7b491f364fa99f64797fbd2ed19d180a6c",
    );
}

// larp-gpu has no SHA-256 dependency. Use one batch of the platform's
// checksum tool, with file names passed as data, never as shell code.
fn sha256(dir: &Path, names: &[String]) -> Vec<String> {
    #[cfg(windows)]
    let output = Command::new("powershell.exe")
        .current_dir(dir)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            r#"$ErrorActionPreference = 'Stop'
            foreach ($name in $env:VODKA_HASH_FILES.Split('|')) {
                (Get-FileHash -LiteralPath $name -Algorithm SHA256).Hash.ToLowerInvariant()
            }"#,
        ])
        .env("VODKA_HASH_FILES", names.join("|"))
        .output()
        .unwrap();
    #[cfg(not(windows))]
    let output = Command::new("sha256sum")
        .current_dir(dir)
        .arg("--")
        .args(names)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let hashes: Vec<_> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert_eq!(hashes.len(), names.len());
    hashes
}

#[test]
fn shipped_replacements() {
    let package = std::env::var_os("VODKA_SHADER_REPLACE_DIR");
    let dir = package
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join("target/shader-replace"));
    assert!(
        dir.is_dir(),
        "missing {}: build larp first or set VODKA_SHADER_REPLACE_DIR to a staged shader-replace folder",
        dir.display()
    );
    let mut expected: BTreeMap<_, _> = SHA256SUMS
        .lines()
        .map(|line| {
            let (digest, name) = line.split_once("  ").unwrap();
            (name, digest)
        })
        .collect();
    // Keep the published list intact. Full now reduces both Wave32 halves
    // of the tile. Its interface and views must still match.
    assert_eq!(
        expected.insert(
            "07c93bfb77fecebb.compute.dxil",
            "892295ba195c17b764f8d2c6fbe281fdd094bd9204feaa1b4ead236ee704a9c8",
        ),
        Some("7cc196a3f7decc337f35036853e84d75bc9d219c416569f6efc86e17f7ddb150")
    );
    assert_eq!(expected.len(), 182);
    // Only the four atlas shaders change with the shared wave reduction.
    assert_eq!(
        expected.insert(
            "002e93a6cc2aa355.compute.dxil",
            "4acb8c74c1ef58f8ac8c932005b8ff78b2d35c4418c2f721c3e4a527318206ff",
        ),
        Some("29a9b3b7e9771f6f13161212b82cc83ec6afad7132f9e17a9f675b0e4d6799e3")
    );
    assert_eq!(
        expected.insert(
            "0e64f14fae060d04.compute.dxil",
            "11a4b4eaf90f26e33d3834c4238827ab0f687c7b9e156a7c32878fdd6797abee",
        ),
        Some("a036d1497769df4aa1af18259cc45afaea24ea9f6331abd96c7150272bc164e7")
    );
    assert_eq!(
        expected.insert(
            "96ccb14ef981fd85.compute.dxil",
            "05c6552e8122994dd100fdb4096ab1f2b83803082714a51203714f00a01ab2cf",
        ),
        Some("d7c036663398cc2d890d7d87cb618006ae2762d3f50148b7dd0c4cc923721ba0")
    );
    assert_eq!(
        expected.insert(
            "dbdbf36298727135.compute.dxil",
            "8d8bf3bafef3137e2828fbe93189c31f4daf16491ce48d1b25976f169ba18ee7",
        ),
        Some("0d7b22c15933e3129e7c94c99827ac9f7b6239e4e39bbfa8a007d493a5178862")
    );

    let mut names = Vec::new();
    for path in files(&dir) {
        let name = path
            .strip_prefix(&dir)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let Some((stem, ext)) = name.rsplit_once('.') else {
            continue;
        };
        if !matches!(
            ext.to_ascii_lowercase().as_str(),
            "dxil" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs"
        ) {
            continue;
        }
        // apps/larp builds retired shaders too. Only the packager excludes them.
        if package.is_none() && RETIRED.contains(&stem) {
            continue;
        }
        assert!(
            expected.contains_key(name.as_str()),
            "unexpected replacement: {name}"
        );
        names.push(name);
    }
    names.sort();
    for name in expected.keys() {
        assert!(
            names.binary_search_by(|s| s.as_str().cmp(name)).is_ok(),
            "missing replacement: {name}"
        );
    }
    for (name, digest) in names.iter().zip(sha256(&dir, &names)) {
        assert_eq!(
            digest,
            expected[name.as_str()],
            "v0.7.2 SHA-256 mismatch: {name}"
        );
    }
}

// From the published vodka-win64.zip (SHA-256
// 1409b689d96a380bb0b36298226e581eb538212732ccae8a753325f211e23760).
const SHA256SUMS: &str = "\
29a9b3b7e9771f6f13161212b82cc83ec6afad7132f9e17a9f675b0e4d6799e3  002e93a6cc2aa355.compute.dxil
6966a9bf74af8a97bd952c3130005f3454dd7bbd10531dcb146c7825ef1fa9b4  002e93a6cc2aa355.compute.interface
0694d3cf4d668885086090694e2df4e54acd1b50ec8faba2c91b3738da7bc890  002e93a6cc2aa355.compute.views
83110541f8e9b9dee35a5e817159a7c02ddbf4d9e0f3a3fc128ea822f212bc57  02737aba304c298a.compute.dxil
5ce5d266ed52f99f228d49938d7b7ce23511aac1b999d70ef44da85c6875dac6  02737aba304c298a.compute.views
7cc196a3f7decc337f35036853e84d75bc9d219c416569f6efc86e17f7ddb150  07c93bfb77fecebb.compute.dxil
5e27d940fcf62c283b5940330170041d732a099b5198be6e5400b9c504d07553  07c93bfb77fecebb.compute.interface
def182a6eccc4e230efbaf5463da4a40246a70b6c93b20ac5d0b555c10354979  07c93bfb77fecebb.compute.views
ce0cdabf5cfdb9036cdb796ea97632234d589e599a437350a10da375bc6807a4  07fb4c723c4241ed.compute.dxil
fb86098da7fa0e57972fda1e54cace9a47b6b1cf8db236b479e9bd2e2bc75a05  0873f80dd84a3c5c.compute.dxil
dccf0ad09ae51baa5e15b6336ed72ff4a5e480ee2f0669b3011af419f1b98402  0873f80dd84a3c5c.compute.views
8f998b4220066541b686538048877f5cb968e414c1466b12f989b01950eab25f  08e50a381bf0a55d.compute.dxil
f40ebddba940798f8261f5fa5d2dd8cf55d44acf88462ae315874ff92292d0b3  08e50a381bf0a55d.compute.views
8c2fe4dac7ff3d25ea021ff9180e9f3995ee96ece42853d78d69cee33deb16f6  0908c3a85098c08c.compute.dxil
2b648af97334ef7a3784544820bb995d4343f3eaa5eb07496dffe0271a6f025c  0aa7934094794dbf.compute.dxil
a036d1497769df4aa1af18259cc45afaea24ea9f6331abd96c7150272bc164e7  0e64f14fae060d04.compute.dxil
bed308a782cc550eec2139e6a168f1201505b37232a5c4c8783c153dd0a4c4d5  0e64f14fae060d04.compute.interface
07a6a56ef8081fedb054154abc5caa90debfe3db377e2ce1dbcb694e95f736ca  0e64f14fae060d04.compute.views
463a908c4d4b0e6a6eea9ba3d712b6b8d1ee53a08922b0a215e6f5b6a7b5d9dc  0f9382de73901605.compute.dxil
cd835a6f6753c9e4edc8c671e444c5be1012a85f81baf7639278b6d9259a72eb  0f9382de73901605.compute.views
c77225f506c4b292e47f38247af3e15bbd54c1c45434a49c2207a41f891de676  0fa0a1fcb90a8d21.compute.dxil
da249b45f77f4bec799b31f06db0c1763697c90305970e0c272b056541a00d7c  0fa0a1fcb90a8d21.compute.views
1f3ccd52ec2410d679d327a257cc652f4adbe89b1ad9ca2585eaf2d323234198  1250dc0656b3c091.compute.dxil
de73eaa758fad2c0e4a55e0d39a3d5f29932c0fc0d3899e7a1b2feaba2c36670  1250dc0656b3c091.compute.views
8f2e21a8c094e5fb2a80f25f538eded5e589eb4e798fa453226d5fcac74d69dd  136986812880cead.compute.dxil
b55732c13a2772c315a1decba02280781c14af5360dac84f93b36d71ef6c0526  17829ac71aab4e8d.compute.dxil
755be56bd17ca178df03d5068a82e7f871e97553f6c9e0f93ed046d3606bcaa4  17829ac71aab4e8d.compute.views
652504ef701942416cff57600051c4ef5a1f6b7844e6e943c99dee7b275dc9e0  191ecaed66eea3b1.compute.dxil
390ffec10220d516bfd2aa332ad335ef0f5f6582a26103cc7ea283abb41088c7  1aa247ed3653b616.compute.dxil
a2ac4f6301fcc7590c01706e127de36e83e2cbe91638c5fa0552542bca62bef4  1f1fbd86759b3da2.compute.dxil
4f354d92a23c340425ea2bb92f013ed7783b382e183f2cb3b1280eec5463ff5a  221925bf9ed4e06e.compute.dxil
e990425751e47790bf2cb141915968e58618f37954592c3634a953274b171e2c  221925bf9ed4e06e.compute.views
1932d4a3e215764cdea167b6aace90d490259f2ac6ad24c52234749e97fd663a  22f3f0f74693bff9.compute.dxil
257b11f2c30b0edeee9606422e3d0c02f6c10469db7b9e707dd3c5d12ebc7090  22f3f0f74693bff9.compute.views
e23b8ceb1be7337e717ebf50f3f2eb07f9244efb3b44743f1d5f82c56124b25d  2561af9577c47289.compute.dxil
3ab6ba2d15c3b19de301ab737c06395931cfcd616b697560b2a1f87d7156713c  2dc364df5d3278b8.compute.cbvs
41ca24a4450a9e602bbeabce12f5b5dd28d81c319059088c034a645949d6b098  2dc364df5d3278b8.compute.dxil
f9fa7c5a957679e82bbc71c58876bb8aa4f77ad3f1ff15df305e053498db89aa  2dc364df5d3278b8.compute.srvs
e8a9e9e7c187d46b2fd4f1fe833448801e9fb10c3f51ab1284d0fe11795fd96a  2dc364df5d3278b8.compute.tsrvs
b6278e47bf62a41455afea4ff537355986365a4b1d62f0801f4f44d2ce79db51  2dc364df5d3278b8.compute.tuavs
0c82b7069ea017570aafcdb133781da43967e9e67d902d64a79b47d63249bd6f  306e8053bb5c7b83.compute.dxil
559c0dc4c830eb3d4d08bcc072edd826633972a4d6e44e99d4c0436d274b221f  306e8053bb5c7b83.compute.views
a0b703a22cffc14320370c9734d17ebc6bd09a63d04b7aab3e5c9a555c6b1da5  32ed072b9f845048.compute.dxil
fd77e535ebd0d5b9ff4979196d2648489921e3d2dfe803ebb327f0327de49d71  32ed072b9f845048.compute.views
263fe8a1076c8d02e4884568126f944bfd40fb252230d5fa1d3b25fc730a74e5  34fb51b8a0312e82.compute.cbvs
8b5727a4db0e9b16fe21ac8071394ebedeb535be5e9c587fd88509c0c946bfd8  34fb51b8a0312e82.compute.dxil
588c9d502849876853d5342914ab70ed92d6b79eadc9757433ea4cc6d158b8e6  34fb51b8a0312e82.compute.srvs
a4bf2c4862347108f0b6d3149dfb6c23be10d8b5634a5b20383949e820c53307  34fb51b8a0312e82.compute.tsrvs
791a1e13ffb5dc1779fd1480c9444c4b10ea13feec9fbbf81265b21c74c3cdcc  34fb51b8a0312e82.compute.tuavs
f6d72e98040e0fa45ea754fc439b18a67acb16de01cd9a1f2ac68b0bc1dcadc5  3592426e3e9142d8.compute.dxil
a68d650b56dc0c9e07602d5956bf2a01d938e40254231dc3771727634b3d08e0  3592426e3e9142d8.compute.views
c736ba9c4a07a444f31d66ee1eef915db85974f967c52d8f26464551b8a6c1ca  36f04a4ed0ad1d9b.compute.dxil
9f7d6e95ea1400b4df9bb9795394dedf86ee5e64a3c9e9335efb9ab1be4ba45b  36f04a4ed0ad1d9b.compute.views
18c54b305de26cb61f5d0f6ad90b4f7b87e56a5069affeba2efa68d27997c4de  381ef16494cc782d.compute.dxil
81aec84ef1ad0581d8176ffb27f2a625181fe34339918fa1a31140bbc3aa995d  381ef16494cc782d.compute.views
91353e5e908c91aacfc5e3f549bb5acaba181cc7597daa1ae7f1a006984f0b8d  3adb6fc86da11a5b.compute.dxil
9a7d6f30c5e89433516bcf11dc51f94955c97702dae1ed276dd78b860bbc3f32  3adb6fc86da11a5b.compute.views
3d713b94d23a4e83375c10d204f12f693a1c3dba7ce3436bd15f76102fbe8f6b  3d121c93c7f9a057.compute.dxil
39bd22beeb4c3b6dfaa66ff3dc6b478ad8a2dd0c3b4fde249dc38d1798dbbbbe  3d121c93c7f9a057.compute.views
f98d8561d3397c4bbfb7d9d00cad14a2a9e01cd9f98f45a61ab99e086d99899e  41d9434155880e8a.compute.dxil
c3a36e4999f2fa3c5f1a5836d523b9a617403ba7e40a1c8849f2bde9c2f3e069  41d9434155880e8a.compute.views
7bef9f9abbad6c360ab2fc66542b2c207d7bf9c137a39464f79cb523e568eb92  43ce3255529b200a.compute.dxil
950eb83d8833d2d9ace127d29a81100451d974b85caf1a12cd3c9cda020207bf  43ce3255529b200a.compute.views
434a458e49263db7e86b6ba61664b58ecaa36e5e7737f5e51d35f6326953e020  47c46db387f30d7e.compute.dxil
060fa5c40fcf96c6e182d1faf2f86309e30d496d0a2b9a2bc4d99f86f90d0ba2  47c46db387f30d7e.compute.views
c232d4ad6225e4bcb44b192019a98d8cc4bd3d850b1badd0279170d49dfd0cbb  4e816e1ef600ddcf.compute.dxil
8cfd2807ff00c3ec4d7e7eeac31ac2e2f60d720d7e126a84ea4381b4167d18dc  4e816e1ef600ddcf.compute.views
f7c5dcd0c02c74228991b845990ebb91e0810d6f746957f48cb7292a2dc9da08  51ada146938b49a2.compute.dxil
dccf0ad09ae51baa5e15b6336ed72ff4a5e480ee2f0669b3011af419f1b98402  51ada146938b49a2.compute.views
257ce4368e3c14ef627f3742fc84da3d2b3bc5dce503ea719f2ccb868111f055  534b3645dd344ab2.compute.dxil
438a1cdb9f3964b50effc31dec12a5856c493d50bd919e023ae981f6eee15399  534b3645dd344ab2.compute.views
75031b21f5d03fb243218d467af4f40dd5c0825dd76ce45a764391e08fdaa180  559d9f0184e15fe3.compute.dxil
eb8231d2dc6b47f5878dba9e47ebdedfca2d9098c8f73d0d1f351effd825d790  559d9f0184e15fe3.compute.views
cf45aa5ce4682cc6d060b6293a07d569138f4712c827fe27b2059049eb9ec6fa  5f13c9550dc4ab39.compute.dxil
3369e75620ab7bc3534e6e47df2dc0c04177ef81795b969a182a17cd50ec2799  5f13c9550dc4ab39.compute.views
6fc0aaabcf05bd0b8e3e74ee529b12492f44dcab8792424dee293efee417f42d  645f920002a6a43f.compute.dxil
2212f5068355d78f487bd3cef85fa88228656504306e7a69de30b790b6693549  645f920002a6a43f.compute.views
f8413fd5efafc3055aba1c6f06e315f3e8ec3d240523239729d18e6cb66129f8  6871d6e4b3ac9a10.compute.dxil
b2af581eab02508304eabc62a4c6bec7fe66b8edcdeff373d18f0fc84768ebba  693d1d787d4a22eb.compute.dxil
3110bc3c3d0a6b2a78599f0fd0a476da24417e9f7ddd08ca7890d584210d67e1  693d1d787d4a22eb.compute.views
d0305be8ead7c4813b31f897ba68a8594c5b0b6cc293130a592129c20d152b22  6d7fe7745ab9c6d8.compute.dxil
0becc4dda929ecae4474756eab4eb6f1490df9c5512cf67afcd3956db236ac05  6d7fe7745ab9c6d8.compute.views
91efa433d6c6d4f8dfdc64f6d43cd6a56503f08f5541b543999d259eb94216af  7c1419b5888b6d38.compute.dxil
c341207ffe65247deaa85313a78d1cf6e4488c2266a4f272d92c9baf75942cf5  7c649c422f6208e4.pixel.dxil
61bd3a8fbd572d082781e20b4ed1093b86ae7437498a90fa2b0ea1354e81b639  7ec122fc9eedf367.compute.dxil
b6b2ed92e901bf81a8a688cde2caa07ec55b37f09cdb3887fd0e33c59fbe30f7  7ec122fc9eedf367.compute.views
60d1e1e67aa65197fbd30007ff79299b9f996550fec408926cbe9de6e517f681  813783478ebb80e6.compute.dxil
a5b0a7ef1da45cde0399b4eaff2c654e2c3dd583b5571698abe014867b2d18fa  813783478ebb80e6.compute.views
28b3a972307fcbd4504158fcc49348081aae9f6594797a7d996897f04ac16434  881646f629ed5b13.compute.dxil
ff9e5c562d38e404780e46b3da5757695d3939524f32087eaba5875f23a824f7  881646f629ed5b13.compute.views
9ef1160a9353bcc4bd8361133ae15e136371944ea23b13082bc5b5077b540c1c  8e5d070d8d4793ea.compute.dxil
a81f22f176a967040b0cf3218035a6033b7d8bd52f5312cb840a65e0a6623426  8e5d070d8d4793ea.compute.views
d867a1c8bc04ab99a2eeafd1fd5eeb189460da7b20a8ab70b676d085edd412fa  926c46bab3b86bd6.compute.dxil
07aa70956a08631f1ce8e2aa4c8352ee5bfb309f9b818f29bbf1ac5cd010a481  940c2635dc1312f4.compute.cbvs
6fa8c43a0c3368fd4189d8e6414b7e21e73775457285fb5d037b714acaa9cef1  940c2635dc1312f4.compute.dxil
4c37b06ab9fbcfd276dd1d231f4faf84997cb55a5f8384b83c6672dc1a092335  940c2635dc1312f4.compute.srvs
67fa050f4c5b80605847cb8bf75989ae891544a183954f973f3f8874d55bd1b6  940c2635dc1312f4.compute.tsrvs
feac2e1a39a8ffdb4d10c533a45143e5dd6925b659978bb669379ed3e47e564a  940c2635dc1312f4.compute.tuavs
d7c036663398cc2d890d7d87cb618006ae2762d3f50148b7dd0c4cc923721ba0  96ccb14ef981fd85.compute.dxil
25677f5d15a51a38a087ef2beb41d4466366f3b941ed3aa2156753c18452d154  96ccb14ef981fd85.compute.interface
c169b8c3c33f97d77cbe8df831bf2571ffb8859ad72f345a0f603f37ed197c7d  96ccb14ef981fd85.compute.views
ccc82dd424d382343186a16d0d402db886e93ebe1f836740213e3f0205ef2eea  9701445db7a7e2f9.compute.dxil
1e9a33983fcabb6cbd822feb4c5060d66d1cfa9cbf01db4bb8b84687cbd0cd42  9701445db7a7e2f9.compute.views
65e21f14bab9a34635c3f00d5db98caa3c53e04bc52c904470490776a3eeb327  9ac4b1d124bf5473.compute.dxil
dfe1e22d022d76d22a95529637510e5bbd9d40fa6d9e657c217ba37736560196  9ac4b1d124bf5473.compute.views
75fc0dcc67f7359b4157f0f79e91fc8b3a7e03ac52ee87949a9e9c577dbbd51a  9ad3577822ed8af2.compute.dxil
17d3659c4770899d12def69ca7b7795156439bacae4c65df6ff1a0669914f745  9ad3577822ed8af2.compute.views
b8f5f9bcf479824b1c1b5048e3c82e74fd054e95841475d6ecc51b676f0a406b  a10179ab7eda0dc3.compute.dxil
e1b9d01e7bbaf287bedad9f42e776c7285971e3e3eee7ed9072017ce051f5690  a1b20bc47e3c9597.compute.dxil
60a0ae625445f43508fc832a5c00c06c16f7d4dc029f5a442962a9ff39aa54ae  a1b20bc47e3c9597.compute.views
27a395fe3ddcc7129e8ae51d14346f27636036ddba2c831e1a11e196d44423d5  a1bf269d5b19f025.compute.dxil
eac80916daf5f2e219aba86bd6ffd70c66c7a930180b407d244274b8c6a05214  a25ed0e3d4d521ba.compute.dxil
271293723b9e8c9fca3ccc4c9deff310c46afba681a5559ec92290cf234d0af5  a41f0b553a07e79d.compute.dxil
1ef7a318a7708b89dacd840f5daefd0b86b8079c3025b8ac75e6325ca52025db  a41f0b553a07e79d.compute.views
cd7d38a8e34344b0d5eb39b8710e958b5d8e975937551463b54d3427918ccc0f  a74a0746279f960d.compute.dxil
36d34a66e2a89bb7e188a36582918c12d393a00448f8aa86ef84fe0153457b9e  a74a0746279f960d.compute.views
6b3f6fa9dfc887f741f67ed20c82da71b95457631602878171e8424922f4fedd  a96bb7e19625fc8d.compute.dxil
953d7d99daf34c87389230aff6d16bb19965c5714440f69f70d828fe566f4b9c  a96bb7e19625fc8d.compute.views
4f8f8c4ebef1f79dea2a24a715febdeaee031a052a1a3d18fa55f6d944465aea  aeb93e0888250bd3.compute.dxil
36d34a66e2a89bb7e188a36582918c12d393a00448f8aa86ef84fe0153457b9e  aeb93e0888250bd3.compute.views
ec6762f7fb63730ba87c2eed85290405ce28d8aadbaf8f0b9170137398e4a1c1  afeea48bbb9913ad.compute.dxil
1d8b63b9c006caec74bd5a99d07b43d3afa4855beeaf0887e136664b25fd22a7  afeea48bbb9913ad.compute.views
c34804d3a396bd14490a36b88bad173a014b5f512a4c7ea437a6baa852815e0a  b0f711280e298008.compute.dxil
cf1cfaa12817a72745b6da9133ce4c9983caee0b6b2287b8aa0ac7ced54411dc  b0f711280e298008.compute.views
0aa7f0d41606b890fbffff0aab3ec777b89dc6228468d9c2601b32fa1553a8e3  b1317a69b11072be.compute.dxil
c037f432833e5b56213caa3a5fa0e89e3aeee68d1915068bac708c524b473137  b1e1f8b58b12a8bb.compute.dxil
59f7c3690e7f50a83e608c39038f4410b8fba6a11ae1dc55f973a86b1d4f22c9  b1e1f8b58b12a8bb.compute.views
6ef6a2abfaaa9de4b3ab5044cc8d1fdc6829ebaee6ecfd4d8349aedd02a19bce  b1eb5db361c10621.compute.dxil
8e30f415df2283d1e7761b907550ae9ff6db27ef09cb12a4aad8d222076cd84d  b58eb3ca6ee46427.compute.dxil
a68d650b56dc0c9e07602d5956bf2a01d938e40254231dc3771727634b3d08e0  b58eb3ca6ee46427.compute.views
bb6a0c16ec509927230f369ec1357d452dab06bb41c6f2221254439ea72e460e  b8f3f7979d6bbc50.compute.dxil
58850d35d2d38b9f68b32cb3b11980fe99ef53e8dc4c7febd587661ae5c2232d  b96880482a17f632.compute.dxil
cb9696c6a4683016dda166f310db8d77f9bd485ee01c882a39ebc3e8cd67eadd  be1e7049f0bd75d0.compute.dxil
220e6d1292fb91d352972a030aaab3fe1aa947aecf88a556de88013bb402695d  be1e7049f0bd75d0.compute.views
cd0cc7d7eebf60a5990b0966e780fe29f64f210f43bb459f7beafe2c60c772b5  be59cd593738e557.compute.dxil
aabaf83916b7ba0df5302f9275d0a4ae4f0c11de99ce6a3dd3c24cdb7f6da018  be59cd593738e557.compute.views
9e4006284143382922b2644586b248e4b363850713c71a898aefed09db4c6b62  c07823591d4c66c0.compute.dxil
5769812c79dfe6013b068bf9ce721003e9d3082a7cebb731a7c766b1d0f1ff35  c2d3fdeffa839418.compute.dxil
bc9cba98501220aab033617aa1a82d34df6e7c3ce62891c2a106b956b5d9df4d  c2d3fdeffa839418.compute.views
1294af1fc5f21c6b7b3a36aa3f425ce86584d916d1f83138b42573c843471200  c3f65a5eb6b8cbb3.pixel.dxil
d6f6892321191e78974422f41c4eba557357043705aa8772b293c51b3a4ea3fb  c4183d3cbee28e8e.compute.dxil
cb9696c6a4683016dda166f310db8d77f9bd485ee01c882a39ebc3e8cd67eadd  c44697c4f620d86e.compute.dxil
220e6d1292fb91d352972a030aaab3fe1aa947aecf88a556de88013bb402695d  c44697c4f620d86e.compute.views
b7b10ce45f054ac86f7d5e4c524d55e67a01d48d0c2b350028c74867930dc70e  ca91c1392fd098a4.compute.dxil
0d558d0d5b03276d37ebd62d074564f12b80b01acd57715ddf09d2fe5338f30e  ca91c1392fd098a4.compute.views
feed89dd705e4d041f46e688c748a56a0597a36de34e21262eaf180f7eecc93c  caf96a3229145fa6.compute.dxil
157563441e3f0547aeafd7fcfd46d77bf24ecff93b8ea67d0564b701447a2f20  caf96a3229145fa6.compute.views
b196ea9da16d79f8669f2d38a8e82a7369ba243d256c89c695481e771c6cc09a  d3c330847c597f3c.compute.dxil
04b49cb90ad78491be59d04952abc188f7d3899f99829cb695341975ce7f9d73  d50c03da6d935d87.compute.dxil
7ef577d66712aa1179396624ad5dc4103d117ee22e2a63710f37737e358b7f80  d50c03da6d935d87.compute.views
b7b10ce45f054ac86f7d5e4c524d55e67a01d48d0c2b350028c74867930dc70e  d5f6125b52723fc9.compute.dxil
15ce69f9b71202d83b3048b7bf6308ec8a2c4098858804a56935cf54859769bd  d5f6125b52723fc9.compute.views
52f924e575a9c07d64eca5cab66ee4a07c3cdfc62a974258465fa3fff1c154d0  d72397c79be4bd1a.compute.dxil
0d7b22c15933e3129e7c94c99827ac9f7b6239e4e39bbfa8a007d493a5178862  dbdbf36298727135.compute.dxil
9b8f516fc98e901b055893712d5806bb4ab8550315e24a0f9098a0d2d1d12dc5  dbdbf36298727135.compute.interface
ec1d216bf4128d1c3d74126bf2194cdcfc591cb677ce8b28e6051b5af8a4f8c4  dbdbf36298727135.compute.views
f5f1da0eba05718141facfaf45ea900fcc1a233f7d27169cb8c7ed8250454bc0  e4a9f58e3acfcf7b.compute.dxil
7f318032e5f6a62eb156563074d8ed66bcf99a68d4fed2962250dae683037124  e4a9f58e3acfcf7b.compute.interface
0de24e4fdf3b3a18d3628372f8f1c231833cfec5d1909afc5266901796d7e1e3  e8c962358d862e3f.compute.dxil
f0813cdae4d06a4f837e9302ca1738f4205843138f75688ca9f74b510d03ffe2  e8c962358d862e3f.compute.views
5a201898bf3d7eb68e2be76c56797e6fab17ed4376b09de23faef0e2085fee8e  e9c39e7efe3c508d.compute.dxil
0dc50cd9ebd53cbf1627df3f7c4b3ae62f90e3dda065b1fcf6a8b41129787bd3  e9c39e7efe3c508d.compute.views
28e2d8de7f754012c678d2fb01d4f98197f3b2a2f2e17742bb7fdf10d6e709ca  eae3498e6553afa8.compute.dxil
9a06085f1f4e6d55e6c842eb594b0e81b4fed132f7b750e991399568f7235f94  ecbdc68c0c21db6f.compute.dxil
ea97f235f62c45c0e6a9ff8f7d77b4ecafce891c9738b44e35cc0bd3ae95a008  f0c91b4d2578f5bf.compute.cbvs
ac3b69f98fd61cd8a626a9383f3727a16c81df44411bde22bb6ead2b270026a6  f0c91b4d2578f5bf.compute.dxil
96e9a094a8b6502b3fb389b4111a873eb9cac8d2c67b4ee31ba6169aa9ad7d03  f0c91b4d2578f5bf.compute.srvs
25c26b541adf19c3eb0d890fea6ea1468dcd9dcfd05ae94db208d44670c3ab00  f0c91b4d2578f5bf.compute.tsrvs
f17cb8e57c176cce1bea2ec88f95bd281ed8ef18a5480f1c4db6fb2c86e98b3d  f0c91b4d2578f5bf.compute.tuavs
38b6eb31bd119d232c5a5d9784ce0356c1688d5fa49c76e2196a9aec76e05a56  f22a76fcb967ee59.compute.dxil
b7684cbc57897c4dffa4fa9a78878ab217da8b1f41a36294adc7383915543d7b  f22a76fcb967ee59.compute.views
c855f6afe093ed3f5d86126af72669027e672f0624c27cfcc92e3ba13f0b7f83  f607780aa8e502d0.compute.dxil
c7c66b35da4ad9482a3305119455e7685d0898106e492358a4663dd1267f721a  f607780aa8e502d0.compute.views
53a4d46ab8162aff49fe1757f93365a8859cccaf1d0c42d1a2aa3f9af6306757  f656e96a62bb116b.compute.dxil
ac53950bf1fa8f2f7808de8923e794b0f57d9afee22e78c75c59e91b81a1877b  f656e96a62bb116b.compute.views
463a908c4d4b0e6a6eea9ba3d712b6b8d1ee53a08922b0a215e6f5b6a7b5d9dc  f76abe011ea678b3.compute.dxil
3b1b5dba8ec8e207e232ce3952a748acda5c7d0e7e38d4145772cddc14749fbc  f76abe011ea678b3.compute.views
616afe7303eae7f4fdf6b73c4507589872d2e9a5c46b8225644ec79195a578c6  fb515ca95d694c18.compute.dxil
bd80b02ebb430507d2e48411f2ffac5aadf8275dbed9c41a9017690730448902  fb515ca95d694c18.compute.views
709660f7e5ae36dd14028c3a200ecf4ff57af608eb63eebdfa9775f5e19b1fe3  ffd9788ba9fec033.compute.dxil
b062bcbae0784633e844c091168ccc1a0abd39a49ced1e243ce3b8761eae179e  ffd9788ba9fec033.compute.views
6cc5bd57d9a5496af2ba30ad24c15c677db0eb38d503fb1c52f082831f5d9f0c  nvidia-od/191ecaed66eea3b1.compute.dxil";
