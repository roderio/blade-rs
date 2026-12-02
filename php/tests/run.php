<?php

// Tests for the Composer launcher. Run with: php php/tests/run.php
// Uses plain PHP (no PHPUnit) so it runs without Composer. Exits non-zero on failure.

declare(strict_types=1);

require __DIR__ . '/../BladeBinary.php';

use BladeRs\BladeBinary;

$failures = 0;
$passed = 0;

function check(bool $ok, string $what): void
{
    global $failures, $passed;
    if ($ok) {
        $passed++;
    } else {
        $failures++;
        fwrite(STDERR, "FAIL: {$what}\n");
    }
}

function temp_dir(): string
{
    $dir = sys_get_temp_dir() . DIRECTORY_SEPARATOR . 'blade-test-' . bin2hex(random_bytes(6));
    mkdir($dir, 0777, true);
    return $dir;
}

/** Entries in $dir, without . and .. */
function entries(string $dir): array
{
    return is_dir($dir) ? array_values(array_diff(scandir($dir), ['.', '..'])) : [];
}

/** A fake `fetch` that serves $files by URL suffix. */
function serve(array $files): callable
{
    return function (string $url) use ($files): string {
        foreach ($files as $suffix => $bytes) {
            if (str_ends_with($url, $suffix)) {
                return $bytes;
            }
        }
        throw new RuntimeException("unexpected download: {$url}");
    };
}

function test(string $name, callable $body): void
{
    try {
        $body();
    } catch (Throwable $e) {
        check(false, "{$name} threw " . get_class($e) . ': ' . $e->getMessage());
    }
}

test('maps_targets', function () {
    $rows = [
        ['Linux', 'x86_64', 'x86_64-unknown-linux-gnu'],
        ['Linux', 'amd64', 'x86_64-unknown-linux-gnu'],
        ['Linux', 'aarch64', 'aarch64-unknown-linux-gnu'],
        ['Linux', 'arm64', 'aarch64-unknown-linux-gnu'],
        ['Darwin', 'x86_64', 'x86_64-apple-darwin'],
        ['Darwin', 'arm64', 'aarch64-apple-darwin'],
        ['Windows', 'AMD64', 'x86_64-pc-windows-msvc'],
        ['Windows', 'x86_64', 'x86_64-pc-windows-msvc'],
        ['FreeBSD', 'amd64', null],
        ['Windows', 'ARM64', null],
    ];
    foreach ($rows as [$os, $machine, $want]) {
        check(BladeBinary::target($os, $machine) === $want, "target({$os}, {$machine})");
    }
});

// Alpine (php:*-alpine images) uses musl; a glibc binary can't run there.
test('maps_musl_targets', function () {
    check(BladeBinary::target('Linux', 'x86_64', true) === 'x86_64-unknown-linux-musl', 'x86_64 musl');
    check(BladeBinary::target('Linux', 'aarch64', true) === null, 'aarch64 musl has no build');
    check(BladeBinary::target('Darwin', 'arm64', true) === 'aarch64-apple-darwin', 'musl flag only matters on Linux');
    check(BladeBinary::asset('x86_64-unknown-linux-musl') === 'blade-cli-x86_64-unknown-linux-musl.tar.gz', 'musl asset');
});

test('asset_and_url', function () {
    check(BladeBinary::asset('x86_64-pc-windows-msvc') === 'blade-cli-x86_64-pc-windows-msvc.zip', 'windows asset');
    check(BladeBinary::asset('aarch64-apple-darwin') === 'blade-cli-aarch64-apple-darwin.tar.gz', 'unix asset');
    check(
        BladeBinary::url('0.1.0', 'blade-cli-aarch64-apple-darwin.tar.gz')
            === 'https://github.com/roderio/blade-rs/releases/download/v0.1.0/blade-cli-aarch64-apple-darwin.tar.gz',
        'url'
    );
});

test('verify_accepts_matching_and_rejects_other', function () {
    $file = temp_dir() . '/a.bin';
    file_put_contents($file, 'hello');
    $sha = hash('sha256', 'hello');
    check(BladeBinary::verify($file, "{$sha}  a.bin\n"), 'matching checksum');
    check(BladeBinary::verify($file, strtoupper($sha)), 'checksum case and missing name');
    check(!BladeBinary::verify($file, str_repeat('0', 64) . '  a.bin'), 'other checksum');
    check(!BladeBinary::verify($file, ''), 'empty checksum');
});

test('checksum_mismatch_leaves_nothing', function () {
    $cache = temp_dir();
    $asset = BladeBinary::asset('x86_64-pc-windows-msvc');
    $fetch = serve([
        "{$asset}.sha256" => str_repeat('0', 64) . "  {$asset}\n",
        $asset => 'not the archive you expected',
    ]);
    $threw = false;
    try {
        BladeBinary::install('0.1.0', 'x86_64-pc-windows-msvc', $cache, $fetch);
    } catch (RuntimeException $e) {
        $threw = str_contains($e->getMessage(), 'checksum') && str_contains($e->getMessage(), 'https://');
    }
    check($threw, 'checksum mismatch throws, naming the URL');
    check(entries($cache) === [], 'nothing left in the cache: ' . implode(', ', entries($cache)));
});

test('installs_from_zip', function () {
    $cache = temp_dir();
    $target = 'x86_64-pc-windows-msvc';
    $asset = BladeBinary::asset($target);
    $zipPath = temp_dir() . "/{$asset}";
    $zip = new ZipArchive();
    $zip->open($zipPath, ZipArchive::CREATE);
    $zip->addFromString("blade-cli-{$target}/blade.exe", 'fake exe');
    $zip->addFromString("blade-cli-{$target}/README.md", 'readme');
    $zip->close();
    $bytes = file_get_contents($zipPath);
    $fetch = serve(["{$asset}.sha256" => hash('sha256', $bytes) . "  {$asset}", $asset => $bytes]);

    $binary = BladeBinary::install('0.1.0', $target, $cache, $fetch);
    check($binary === $cache . DIRECTORY_SEPARATOR . '0.1.0' . DIRECTORY_SEPARATOR . 'blade.exe', "zip binary path {$binary}");
    check(@file_get_contents($binary) === 'fake exe', 'zip binary contents');
    check(entries($cache) === ['0.1.0'], 'only the version dir is left: ' . implode(', ', entries($cache)));
});

test('installs_from_tar_gz', function () {
    $cache = temp_dir();
    $target = 'aarch64-apple-darwin';
    $asset = BladeBinary::asset($target);
    $dir = temp_dir();
    $tar = new PharData("{$dir}/blade.tar");
    $tar->addFromString("blade-cli-{$target}/blade", 'fake binary');
    $tar->compress(Phar::GZ);
    $bytes = file_get_contents("{$dir}/blade.tar.gz");
    $fetch = serve(["{$asset}.sha256" => hash('sha256', $bytes), $asset => $bytes]);

    $binary = BladeBinary::install('0.1.0', $target, $cache, $fetch);
    check(basename($binary) === 'blade', "tar binary name {$binary}");
    check(@file_get_contents($binary) === 'fake binary', 'tar binary contents');
});

test('exit_code_passes_through', function () {
    $exe = realpath(__DIR__ . '/../../target/debug/blade' . (PHP_OS_FAMILY === 'Windows' ? '.exe' : ''));
    if ($exe === false) {
        check(false, 'build the CLI first: cargo build -p blade-cli');
        return;
    }
    $dir = temp_dir() . DIRECTORY_SEPARATOR . 'with space';
    mkdir($dir);
    file_put_contents("{$dir}/bad.blade.php", "@if(\$a)\n");
    putenv("BLADE_BINARY={$exe}");
    $err = fopen('php://memory', 'w+');
    check(BladeBinary::run(['blade', '--version'], $err) === 0, '--version exits 0');
    check(BladeBinary::run(['blade', 'lint', '--format', 'json', "{$dir}/bad.blade.php"], $err) === 1, 'lint error exits 1');
    putenv('BLADE_BINARY');
});

test('dev_version_explains', function () {
    putenv('BLADE_BINARY');
    $err = fopen('php://memory', 'w+');
    $code = BladeBinary::run(['blade', '--version'], $err, null);
    rewind($err);
    $message = stream_get_contents($err);
    check($code === 2, "dev install exits 2, got {$code}");
    check(str_contains($message, 'BLADE_BINARY') && str_contains($message, 'tagged release'), "dev message: {$message}");
});

// With display_errors on (common in dev php.ini), PHP prints warnings to stdout,
// which would corrupt `blade lint --format json`. Failures must be exceptions only.
test('failures_print_nothing_and_suggest_blade_binary', function () {
    $blocker = temp_dir() . '/not-a-dir';
    file_put_contents($blocker, 'a file where the cache dir should be');
    $old = ini_set('display_errors', '1');
    ob_start();
    $message = '';
    try {
        BladeBinary::install('0.1.0', 'x86_64-pc-windows-msvc', $blocker . '/cache', serve([]));
    } catch (RuntimeException $e) {
        $message = $e->getMessage();
    }
    $printed = ob_get_clean();
    ini_set('display_errors', (string) $old);
    check($printed === '', "nothing printed, got: {$printed}");
    check(str_contains($message, 'BLADE_BINARY'), "read-only hint: {$message}");
});

test('write_failure_is_not_a_checksum_error', function () {
    $threw = '';
    try {
        BladeBinary::write(temp_dir() . '/missing/dir/file.zip', 'bytes');
    } catch (RuntimeException $e) {
        $threw = $e->getMessage();
    }
    check(str_contains($threw, 'could not write'), "write error: {$threw}");
});

test('prerelease_versions_are_releases', function () {
    check(BladeBinary::normalizeVersion('v0.1.0') === '0.1.0', 'plain tag');
    check(BladeBinary::normalizeVersion('v0.2.0-rc.1') === '0.2.0-rc.1', 'prerelease tag');
    check(BladeBinary::normalizeVersion('dev-main') === null, 'branch');
    check(BladeBinary::normalizeVersion('0.1.x-dev') === null, 'branch alias');
    check(BladeBinary::normalizeVersion(null) === null, 'unknown');
});

// Clean up every temp dir this run created.
foreach (glob(sys_get_temp_dir() . DIRECTORY_SEPARATOR . 'blade-test-*') ?: [] as $dir) {
    $items = new RecursiveIteratorIterator(
        new RecursiveDirectoryIterator($dir, FilesystemIterator::SKIP_DOTS),
        RecursiveIteratorIterator::CHILD_FIRST
    );
    foreach ($items as $item) {
        $item->isDir() ? @rmdir($item->getPathname()) : @unlink($item->getPathname());
    }
    @rmdir($dir);
}
check(glob(sys_get_temp_dir() . DIRECTORY_SEPARATOR . 'blade-test-*') === [], 'temp dirs cleaned up');

echo "\n{$passed} checks passed, {$failures} failed\n";
exit($failures === 0 ? 0 : 1);
