//! BCPack: lossless packing of BC1-BC7 block streams, as the console's
//! DirectStorage hardware unpacks them, decoded by the fast-bcpack crate. The
//! format's constant tables are `bcpack-tables.bin` beside this file. BC2 needs
//! tables of its own, which larp does not ship (no title data uses it).

pub use fast_bcpack::{Error, TABLES_SIZE};

const TABLE_FILE: &[u8] = include_bytes!("bcpack-tables.bin");

/// What decides this decoder's output: the crate's version and the tables.
/// A published crate version never changes and the pin is exact, so any new
/// decoder arrives with a new version. The storage module's store of decoded
/// results is emptied when it changes.
pub const IDENTITY: [&[u8]; 2] = [fast_bcpack::VERSION.as_bytes(), TABLE_FILE];

pub struct Tables(fast_bcpack::Tables);

impl Tables {
    pub fn builtin() -> Result<Tables, Error> {
        Tables::parse(TABLE_FILE)
    }

    pub fn parse(bytes: &[u8]) -> Result<Tables, Error> {
        fast_bcpack::Tables::parse(bytes).map(Tables)
    }
}

/// Unpacks `src`, a stream of BC format `bc`, into `dst`, whose length gives
/// the block count. The stream carries no size: bytes after its end are
/// ignored, a stream that runs out is an error, and `dst` is left untouched on
/// an error. Each thread keeps the crate's record buffer, in host memory,
/// between calls: up to 8 MiB, the records of a 4 MiB BC6H or BC7 request. So
/// on a CPU with AVX2 a warm worker decodes without allocating; the scalar
/// fallback allocates on every call.
pub fn decode(bc: u8, src: &[u8], dst: &mut [u8], tables: &Tables) -> Result<(), Error> {
    fast_bcpack::decode(bc, src, dst, &tables.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    const BC1: &str = "101010101010101003030303030303030101204020204020010104100404100400000000000000000202051105051105101010100303030301010101010101010000000002020202";
    const BC4: &str = "101010101010101003030303030303030101010140404040010101011010101000000000000000000202020211111111101010100303030340404040101010100000000011111111";

    /// larpcity/larp#1855's streams, refused by the decoder before this one;
    /// the expected blocks are GDK `BCPackDecompress` output.
    #[test]
    fn decodes_the_bc1_and_bc4_streams_of_issue_1855() {
        let tables = Tables::builtin().unwrap();
        for (bc, packed, expected) in [(1, BC1, "00000000aaaaaaaa"), (4, BC4, "8080499224499224")] {
            let mut out = [0; 8];
            decode(bc, &unhex(packed), &mut out, &tables).unwrap();
            assert_eq!(out[..], unhex(expected)[..], "BC{bc}");
        }
    }

    #[test]
    fn ignores_the_bytes_after_the_stream_and_refuses_a_short_one() {
        use fast_bcpack::{encode, format::Mode};
        let tables = Tables::builtin().unwrap();
        for (bc, mode) in [
            (1, Mode::Bc1),
            (3, Mode::Bc3),
            (4, Mode::Bc4),
            (5, Mode::Bc5),
            (6, Mode::Bc6h),
            (7, Mode::Bc7),
        ] {
            for blocks in [255, 256, 257] {
                let (packed, _) = encode::synthetic(mode, blocks as u64, blocks, 64, &tables.0);
                let mut want = vec![0; blocks * mode.block_bytes()];
                decode(bc, &packed, &mut want, &tables).unwrap();
                for (len, byte) in [1, 31, 257]
                    .into_iter()
                    .flat_map(|n| [(n, 0), (n, 1), (n, 0xff)])
                {
                    let followed = [&packed[..], &vec![byte; len]].concat();
                    let mut out = vec![7; want.len()];
                    decode(bc, &followed, &mut out, &tables).unwrap();
                    assert!(
                        out == want,
                        "BC{bc}, {blocks} blocks, then {len} x {byte:#04x}"
                    );
                }
                let mut kept = vec![7; want.len()];
                assert!(decode(bc, &packed[..packed.len() - 1], &mut kept, &tables).is_err());
                assert!(
                    kept.iter().all(|&b| b == 7),
                    "BC{bc}, {blocks} blocks: a refusal wrote"
                );
            }
        }
    }

    #[test]
    fn refuses_a_table_file_whose_models_are_not_the_mdus() {
        let mut bytes = TABLE_FILE.to_vec();
        let first = u16::from_le_bytes([bytes[0], bytes[1]]);
        bytes[..2].copy_from_slice(&(first + 1).to_le_bytes());
        assert!(Tables::parse(&bytes).is_err());
    }

    #[test]
    fn refuses_a_table_file_of_the_wrong_size() {
        assert!(Tables::parse(&TABLE_FILE[..TABLE_FILE.len() - 1]).is_err());
        let mut oversized = TABLE_FILE.to_vec();
        oversized.push(0);
        assert!(Tables::parse(&oversized).is_err());
        assert!(Tables::parse(&[]).is_err());
    }

    struct Case {
        bc: u8,
        name: &'static str,
        size: usize,
        hash: u64,
        packed: &'static str,
    }

    /// Synthetic streams from Darner's BCPack regressions (GPL-3.0-or-later,
    /// https://git.gtahub.st/TrustNo1/Darner, `docs/bcpack.md`), each with the
    /// length and FNV-1a hash of GDK `BCPackDecompress` output.
    const GDK_CASES: &[Case] = &[
        Case {
            bc: 3,
            name: "bc3-ep1-ix92",
            size: 16,
            hash: 0x6959c6af874abaa5,
            packed: concat!(
                "101010101010101004040404040404040101011010101004000002080808080170e0000000000000",
                "c0200309090909020000021111111105101010100404040410040101080102020000000009020303",
                "11050202",
            ),
        },
        Case {
            bc: 3,
            name: "bc3-gdk-roundtrip-4",
            size: 4112,
            hash: 0x6de54e5a044a2261,
            packed: concat!(
                "dbdbdedddddddddc0303030303030303010101010101010104044810101010080c0ceb8d8d8d8d26",
                "2626a2e2e2e2e2aedddcdede0303030301010101100848488d26ebebe2aea2a2",
            ),
        },
        Case {
            bc: 3,
            name: "bc3-request",
            size: 1024,
            hash: 0x5de0ab2efdefac25,
            packed: concat!(
                "1f1f1f1f1f1f1f1f03830303030303030101010101010101083fa622222222101dff2e0a0a0a0a7c",
                "20f180c0c0c0c060131f1f1f1fe203030303010101012210a6a60a7c2e2ec060808013d213c213b2",
                "13a2139213821372136213521342133213221312130212f212e212d212c212b212a2129212821272",
                "126212521242123212221212120211f211e211d211c211b211a21192118211721162115211421132",
                "11221112110210f210e210d210c210b210a210921082107210621052104210321022101210021001",
            ),
        },
        Case {
            bc: 5,
            name: "bc5-ep1-ix92",
            size: 16,
            hash: 0x6d9df9ccaf4ea152,
            packed: concat!(
                "101010101010101004040404040404040101010110101010000002020808080870e0000000000000",
                "c0200303090909090000020211111111101010100404040410101010080808080000000009090909",
                "11111111",
            ),
        },
        Case {
            bc: 5,
            name: "bc5-gdk-roundtrip-1",
            size: 1024,
            hash: 0x8dd45b4f75066d25,
            packed: concat!(
                "90dbdededddddddd03030303030303030401010101010101000110100404040480007c7c06060606",
                "00826060a0a0a0a0ddddddddd003030303120101010180040404042d0606060601a0a0a0a0cfa1a1",
                "a1a1a1a1a1a1a1a1a1a01ff31e",
            ),
        },
        Case {
            bc: 5,
            name: "bc5-request",
            size: 1024,
            hash: 0x2d402e6ba5d6aea5,
            packed: concat!(
                "1f1f1f1f1f1f1f1f03830303030303030101010101010101083fa6a6222222221dff2e2e0a0a0a0a",
                "20f18080c0c0c0c0131f1f1f1fe20303030301010101222222220a0a0a0ac0c0c0c013d213c213b2",
                "13a2139213821372136213521342133213221312130212f212e212d212c212b212a2129212821272",
                "126212521242123212221212120211f211e211d211c211b211a21192118211721162115211421132",
                "11221112110210f210e210d210c210b210a210921082107210621052104210321022101210021001",
            ),
        },
        Case {
            bc: 6,
            name: "bc6-ep1-ix92",
            size: 16,
            hash: 0x0ea79b2452348c89,
            packed: concat!(
                "101010101010101004040404040404040101010101040404000002020201010170e0000000000000",
                "c0200303030202020000020202050505101010101010101004040404040404041010100101010104",
                "0808080202020201000000000000000009090903030303021111110202020205",
            ),
        },
        Case {
            bc: 6,
            name: "bc6-gdk-roundtrip-0",
            size: 512,
            hash: 0x5f48fa889a752ea5,
            packed: concat!(
                "1c11dedededcdcdc060303030303030344fe010101010101232e080808010101ffdb1d1d1d000000",
                "f835404040444444ffdddddddede9fdeec030303030305030101010101010111020202080810082a",
                "0101011d1dff1d165050504040ea40bb39187fb297276fd00a402c84237eaa2098847e5e8afad82f",
                "7e0c355329f27a82e4d89df1ba68702b5da49f5025d596e92060acc67e6c6f231a",
            ),
        },
        Case {
            bc: 6,
            name: "bc6-request",
            size: 1024,
            hash: 0x1f1924f92f74a325,
            packed: concat!(
                "1f1f1f1f1f1f1f1f03830303030303030101010101010101083fa6a6a61010101dff2e2e2e7c7c7c",
                "20f1808080606060131f1f1f1f1f1f1fe203030303030303010101010101011f222222a6a6a6a603",
                "0a0a0a2e2e2e2e01c0c0c080808080107c6013d213c213b213a21392138213721362135213421332",
                "13221312130212f212e212d212c212b212a2129212821272126212521242123212221212120211f2",
                "11e211d211c211b211a2119211821172116211521142113211221112110210f210e210d210c210b2",
                "10a210921082107210621052104210321022101210021001",
            ),
        },
        Case {
            bc: 6,
            name: "bc6-mode1-partition1",
            size: 16,
            hash: 0xdb8765aac1b58ce8,
            packed: concat!(
                "101010101010101004040404040404040101010101040404000002020201010102e0000000000000",
                "01200303030202020200020202050505101010101010101004040404040404041010100101010104",
                "0808080202020200000000000000000409090903030303091111110202020200",
            ),
        },
        Case {
            bc: 6,
            name: "bc6-mode11-partition0",
            size: 16,
            hash: 0x7f13062333c576ce,
            packed: concat!(
                "1010101010101010040404040404040401010101010404040000020202010101c050000000000000",
                "50100303030202020000020202050505101010101010101004040404040404041010100101010104",
                "0808080202020200000000000000005409090903030303001111110202020205",
            ),
        },
        Case {
            bc: 7,
            name: "bc7-ep1-ix92",
            size: 16,
            hash: 0x294124880dfc9244,
            packed: concat!(
                "101010101010101004040404040404040101010101010140000002020202024070e0000000000000",
                "c0200303030303410000020202020241101010101010101004040404040404044004100101010104",
                "4001080202020201000000000000000041020903030303024105110202020205",
            ),
        },
        Case {
            bc: 7,
            name: "bc7-gdk-roundtrip-0",
            size: 512,
            hash: 0xf645543ef6cbd325,
            packed: concat!(
                "1c10dededededede060303030303030301100101010101010c00080808080804ffc01d1d1d1d1d06",
                "f900404040404080fcdedcdddededede50d00303030303030a010101010101038004010208080801",
                "590600011d1d1d08848044504040401d23405023010077a7a7277ea7a7a7a77ea7a7a7a77ea7a7a7",
                "a77aa7a7a7a7baa7a7a7a79fa7a7a7a720a7a7a7a7a0a000",
            ),
        },
        Case {
            bc: 7,
            name: "bc7-request",
            size: 1024,
            hash: 0x774fba5eb1b54b25,
            packed: concat!(
                "1e1e1e1e1e1e1e1e03830a0a0a0a0a040101101010101070083f67676767671e1dff222222222248",
                "20f10e0e0e0e0ea2130202020202051ee2041e1e1e1e1e1e7003030a0a0a0a1e1e01021010101003",
                "4810256767676701a27c0322222222100560840e0e0e0e7c020202026013d213c213b213a2e3e3e3",
                "e3e3e3e313e3e3921382137213621352134213321322134d4d4d4d4d4d4d4d124d130212f212e212",
                "d212c212b212a2129229292929292929122929821272126212521242123212221212121f1f1f1f1f",
                "1f1f1f021f11f211e211d211c211b211a211921182a4a4a4a4a4a4a411a4a4721162115211421132",
                "112211121102109d9d9d9d9d9d9d9df29d10e210d210c210b210a210921082107210621052104210",
                "321022101210021001",
            ),
        },
        Case {
            bc: 7,
            name: "bc7-control100",
            size: 16,
            hash: 0x4d52b523c970c4f6,
            packed: concat!(
                "1010101010101010040404040404040401010101010101400000020202020240e070000000000000",
                "40900303030303410000020202020241101010101010101004040404040404044004100101010104",
                "4001080202020200000000000000002041020903030303184105110202020200",
            ),
        },
    ];

    fn fnv(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
    }

    #[test]
    fn matches_gdk_output_for_bc3_bc5_bc6h_and_bc7() {
        let tables = Tables::builtin().unwrap();
        for case in GDK_CASES {
            let packed = unhex(case.packed);
            let mut out = vec![0; case.size];
            decode(case.bc, &packed, &mut out, &tables).expect(case.name);
            assert_eq!(fnv(&out), case.hash, "{}", case.name);
            if !case.name.ends_with("-request") {
                continue;
            }
            for cut in [1, packed.len() / 2] {
                let mut kept = vec![7; case.size];
                let truncated = decode(case.bc, &packed[..cut], &mut kept, &tables);
                assert!(truncated.is_err(), "{} cut at {cut}", case.name);
                assert!(
                    kept.iter().all(|&b| b == 7),
                    "{} cut at {cut} wrote",
                    case.name
                );
            }
            for byte in [0, 1, 0xff] {
                let followed = [&packed[..], &[byte; 8]].concat();
                decode(case.bc, &followed, &mut out, &tables).expect(case.name);
                assert_eq!(
                    fnv(&out),
                    case.hash,
                    "{} followed by {byte:#04x}",
                    case.name
                );
            }
        }
    }
}
