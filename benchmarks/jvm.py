"""Convert the JVM JMH reports to the published throughput and memory measurements."""

from __future__ import annotations

import csv
import json
import re
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[1]
REPORTS = ROOT / 'jvm' / 'build' / 'benchmarks'
OUTPUT = ROOT / 'docs' / 'benchmarks' / 'jvm.csv'

OPERATIONS = {
    'encode': ('Base64', 'Standard encode', ('hashcodecs', 'jdk', 'commons')),
    'decode': ('Base64', 'Standard decode', ('hashcodecs', 'jdk', 'commons')),
    'encodeUrl': ('Base64', 'URL-safe encode', ('hashcodecs', 'jdk')),
    'decodeUrl': ('Base64', 'URL-safe decode', ('hashcodecs', 'jdk')),
    'murmur32': ('MurmurHash3', 'x86-32', ('hashcodecs', 'commons', 'guava', 'hash4j')),
    'murmur128': ('MurmurHash3', 'x64-128', ('hashcodecs', 'commons', 'guava', 'hash4j', 'openhft')),
    'xxh64': ('XXH3', '64-bit', ('hashcodecs', 'hash4j', 'openhft')),
    'xxh128': ('XXH3', '128-bit', ('hashcodecs', 'hash4j', 'openhft')),
}
LIBRARIES = {
    'hashcodecs': 'hashcodecs',
    'jdk': 'JDK',
    'commons': 'Commons Codec',
    'guava': 'Guava',
    'hash4j': 'hash4j',
    'openhft': 'OpenHFT',
}
SIZES = {64: '64 B', 4096: '4 KiB', 1048576: '1 MiB'}
FIELDS = (
    'chart',
    'panel',
    'input',
    'implementation',
    'gib_per_second',
    'ops_per_second',
    'heap_bytes_per_op',
    'peak_rss_mib',
)


def measurements(jdk: int) -> dict[tuple[str, int], tuple[float, float, float]]:
    """The single-threaded JMH run reports one peak RSS per fork, in benchmark order."""
    directory = REPORTS / f'jdk{jdk}'
    results = json.loads((directory / 'results.json').read_text(encoding='utf-8'))
    peaks = re.findall(r'VmHWM:\s*(\d+) kB', (directory / 'forks.log').read_text(encoding='utf-8'))
    values = {}
    for result, rss in zip(results, peaks, strict=True):
        name = result['benchmark'].rsplit('.', 1)[-1]
        size = int(result['params']['size'])
        if result['jdkVersion'].split('.')[0] != str(jdk) or result['threads'] != 1 or result['forks'] != 1:
            raise ValueError(f'{name}: expected a single-threaded JDK {jdk} run with one fork')
        if (name, size) in values:
            raise ValueError(f'duplicate result for {name} at {size} bytes')

        rate = result['primaryMetric']
        heap = result['secondaryMetrics']['gc.alloc.rate.norm']
        if rate['scoreUnit'] != 'ops/s' or heap['scoreUnit'] != 'B/op':
            raise ValueError(f'{name}: expected operations per second and bytes per operation')
        values[name, size] = (median(rate['rawData'][0]), median(heap['rawData'][0]), int(rss) / 1024)
    return values


def main() -> None:
    runs = {jdk: measurements(jdk) for jdk in (21, 26)}
    rows = []
    for operation, (algorithm, panel, libraries) in OPERATIONS.items():
        for jdk, results in runs.items():
            for library in libraries:
                for size, label in SIZES.items():
                    rate, heap, rss = results.pop((f'{operation}_{library}', size))
                    rows.append(
                        (
                            f'JVM {algorithm} throughput',
                            f'{panel} · JDK {jdk}',
                            label,
                            LIBRARIES[library],
                            f'{rate * size / 2**30:.4f}',
                            f'{rate:.2f}',
                            f'{heap:.2f}',
                            f'{rss:.2f}',
                        )
                    )
    if any(runs.values()):
        raise ValueError('unexpected JMH benchmark results')
    with OUTPUT.open('w', encoding='utf-8', newline='') as output:
        writer = csv.writer(output, lineterminator='\n')
        writer.writerow(FIELDS)
        writer.writerows(rows)


if __name__ == '__main__':
    main()
