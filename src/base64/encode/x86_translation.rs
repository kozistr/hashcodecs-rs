// Expand inside each kernel so LLVM can use that kernel's instruction encoding.
macro_rules! translation_helpers {
    ($feature:literal) => {
        #[target_feature(enable = $feature)]
        fn ascii_from_indices_128(indices: __m128i, offsets: __m128i) -> __m128i {
            let reduced = _mm_subs_epu8(indices, _mm_set1_epi8(51));
            let lower = _mm_cmpgt_epi8(indices, _mm_set1_epi8(25));
            let reduced = _mm_sub_epi8(reduced, lower);
            _mm_add_epi8(_mm_shuffle_epi8(offsets, reduced), indices)
        }

        #[target_feature(enable = $feature)]
        fn standard_offsets_128<const URLSAFE: bool>() -> __m128i {
            _mm_setr_epi8(
                b'A' as i8,
                (b'a' - 26) as i8,
                -4,
                -4,
                -4,
                -4,
                -4,
                -4,
                -4,
                -4,
                -4,
                -4,
                if URLSAFE { -17 } else { -19 },
                if URLSAFE { 32 } else { -16 },
                0,
                0,
            )
        }
    };
}

pub(super) use translation_helpers;
