// The entries of `by_hash::ROUNDED_POINT_SAMPLES` are data only. Each affected
// program is keyed by `crate::emit::rules_for`, outside the global translator key.
&[
    // cascadeshadows_processing:CS_MinMaxGenerateMipMaps (#1246). Nine image_sample_l
    // instructions build levels 4..7 from the corners of 2x2 blocks of the previous
    // level. At n * (1 / width) on a non-power-of-two atlas, NVIDIA can return n - 1.
    // A shifted min/max then feeds the 16x16 tile classifier (9991e29feaa26e3e).
    0x52a8_6f2c_41d1_882b,
]
