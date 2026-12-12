// The entries of `by_hash::PLAIN_COPIES`: data only, read by the code there (which says what
// an entry means); not part of the translator's identity (`crate::sources`): each
// program's cache key takes what applies to it (`crate::emit::rules_for`).
&[
    // The two ray-traced local shadow trace passes that have no replacement. Each ends by
    // storing a pixel's packed history code, (min(3, k) << 6) | round(63 sqrt v), both to the
    // history atlas (table +0x140) and to the light passes' atlas (table +0x160). The light
    // passes read the second as plain visibility round(255 v), as the replaced trace passes
    // (002e93a6cc2aa355, 0e64f14fae060d04, 96ccb14ef981fd85, dbdbf36298727135) and the filter
    // (b1eb5db361c10621) write it: read as plain, the code's class bits made a light's tiles
    // that the filter leaves alone a pattern of 1-pixel columns (a pixel traced this frame
    // beside one carried, one class apart: 63 / 127 for v = 1), the "bars" on the wall and in
    // the fridge display (frame captures 7583 and 6591, the light grids' regions 5 and 6).
    // The offsets are the stores to +0x160.
    (0xe6ac855a4cddb16d, &[0x70b0, 0x70c4]), // s[0:7] from 0x160 at 0x7064
    (0xeb9a057a81d18c42, &[0x6410]),         // s[8:15] from 0x160 at 0x63f0
]
