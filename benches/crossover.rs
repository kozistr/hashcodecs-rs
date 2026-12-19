use std::hint;
use std::time::Duration;

use base64::Engine;
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};

mod support;

const BASE64_ENCODE_SIZES: [usize; 10] = [15, 16, 31, 32, 47, 48, 51, 52, 103, 104];
const BASE64_DECODE_SIZES: [usize; 8] = [12, 16, 28, 32, 60, 64, 124, 128];
const MURMUR_SIZES: [usize; 6] = [15, 16, 31, 32, 255, 256];
const MURMUR_X86_128_SIZES: [usize; 12] = [15, 16, 31, 32, 63, 64, 127, 128, 129, 255, 256, 257];
const MURMUR_X64_SIZES: [usize; 12] = [15, 16, 31, 32, 64, 255, 256, 384, 511, 512, 513, 1024];

fn base64_encode(c: &mut Criterion) {
    let mut group = c.benchmark_group("base64_encode_crossover");

    for size in BASE64_ENCODE_SIZES {
        let input = support::data(size, 17);
        assert_eq!(
            hashcodecs::base64::b64encode(&input),
            base64::engine::general_purpose::STANDARD.encode(&input)
        );
        group.throughput(Throughput::Bytes(size as u64));
        group.bench_with_input(BenchmarkId::from_parameter(size), &input, |bench, input| {
            bench.iter(|| hashcodecs::base64::b64encode(hint::black_box(input)));
        });
    }

    group.finish();
}

fn base64_decode(c: &mut Criterion) {
    let mut group = c.benchmark_group("base64_decode_crossover");

    for size in BASE64_DECODE_SIZES {
        let input = vec![b'A'; size];
        let expected = base64::engine::general_purpose::STANDARD
            .decode(&input)
            .unwrap();
        assert_eq!(hashcodecs::base64::b64decode(&input).unwrap(), expected);
        group.throughput(Throughput::Bytes(expected.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(size), &input, |bench, input| {
            bench.iter(|| hashcodecs::base64::b64decode(hint::black_box(input)).unwrap());
        });
    }

    group.finish();
}

macro_rules! murmur_group {
    ($criterion:expr, $name:literal, $function:path, $reference:path, $sizes:expr) => {{
        let mut group = $criterion.benchmark_group($name);

        for size in $sizes {
            let input = support::data(size, 17);
            assert_eq!($function(&input, 42), $reference(&input, 42));
            group.throughput(Throughput::Bytes(size as u64));
            group.bench_with_input(BenchmarkId::from_parameter(size), &input, |bench, input| {
                bench.iter(|| $function(hint::black_box(input), 42));
            });
        }

        group.finish();
    }};
}

fn murmur3(c: &mut Criterion) {
    murmur_group!(
        c,
        "murmur_x86_32_crossover",
        hashcodecs::murmur3::murmur3_x86_32,
        murmurs::murmur3_x86_32,
        MURMUR_SIZES
    );
    murmur_group!(
        c,
        "murmur_x86_128_crossover",
        hashcodecs::murmur3::murmur3_x86_128,
        murmurs::murmur3_x86_128,
        MURMUR_X86_128_SIZES
    );
    murmur_group!(
        c,
        "murmur_x64_128_crossover",
        hashcodecs::murmur3::murmur3_x64_128,
        murmurs::murmur3_x64_128,
        MURMUR_X64_SIZES
    );
}

fn crossover(c: &mut Criterion) {
    support::pin_to_one_cpu();
    base64_encode(c);
    base64_decode(c);
    murmur3(c);
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .measurement_time(Duration::from_secs(1))
        .sample_size(support::SAMPLE_SIZE)
        .warm_up_time(Duration::from_millis(300));
    targets = crossover
}
criterion_main!(benches);
