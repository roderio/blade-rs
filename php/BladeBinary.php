<?php

declare(strict_types=1);

namespace BladeRs;

use FilesystemIterator;
use Phar;
use PharData;
use RecursiveDirectoryIterator;
use RecursiveIteratorIterator;
use RuntimeException;
use Throwable;
use ZipArchive;

/**
 * Runs the native `blade` binary for Composer installs of roderio/blade-rs.
 *
 * On first run it downloads the prebuilt binary for this platform from the GitHub
 * release matching the installed package version, checks its SHA-256, and caches it
 * in the package's `.cache` directory. Set BLADE_BINARY to use a binary of your own.
 */
final class BladeBinary
{
    public const PACKAGE = 'roderio/blade-rs';
    public const RELEASES = 'https://github.com/roderio/blade-rs/releases/download';

    /**
     * The release target for an OS family (PHP_OS_FAMILY) and machine (php_uname('m')).
     * $musl is for Linux with musl libc (Alpine), where glibc binaries can't run.
     */
    public static function target(string $os, string $machine, bool $musl = false): ?string
    {
        $arch = match (strtolower($machine)) {
            'x86_64', 'amd64' => 'x86_64',
            'aarch64', 'arm64' => 'aarch64',
            default => null,
        };
        if ($os === 'Linux' && $musl) {
            return $arch === 'x86_64' ? 'x86_64-unknown-linux-musl' : null;
        }
        return match ([$os, $arch]) {
            ['Linux', 'x86_64'] => 'x86_64-unknown-linux-gnu',
            ['Linux', 'aarch64'] => 'aarch64-unknown-linux-gnu',
            ['Darwin', 'x86_64'] => 'x86_64-apple-darwin',
            ['Darwin', 'aarch64'] => 'aarch64-apple-darwin',
            ['Windows', 'x86_64'] => 'x86_64-pc-windows-msvc',
            default => null,
        };
    }

    /** The release archive for a target. */
    public static function asset(string $target): string
    {
        return "blade-cli-{$target}" . (str_contains($target, 'windows') ? '.zip' : '.tar.gz');
    }

    public static function url(string $version, string $asset): string
    {
        return self::RELEASES . "/v{$version}/{$asset}";
    }

    /** The installed package version, or null for a dev install (a branch, not a tag). */
    public static function version(): ?string
    {
        $versions = '\Composer\InstalledVersions';
        if (!class_exists($versions) || !$versions::isInstalled(self::PACKAGE)) {
            return null;
        }
        return self::normalizeVersion($versions::getPrettyVersion(self::PACKAGE));
    }

    /**
     * A tag like `v0.1.0` or `v0.2.0-rc.1` without its `v`, or null for a branch
     * (`dev-main`, `0.1.x-dev`), which has no release to download.
     */
    public static function normalizeVersion(?string $pretty): ?string
    {
        $version = ltrim((string) $pretty, 'v');
        return preg_match('/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/', $version) === 1 ? $version : null;
    }

    /** Writes $bytes to $path, or throws. */
    public static function write(string $path, string $bytes): void
    {
        if (@file_put_contents($path, $bytes) !== strlen($bytes)) {
            throw new RuntimeException("could not write {$path} (is the disk full?)");
        }
    }

    /** Whether $file matches a `<sha256>  <name>` checksum line. */
    public static function verify(string $file, string $checksum): bool
    {
        if (preg_match('/^\s*([0-9a-fA-F]{64})\b/', $checksum, $m) !== 1) {
            return false;
        }
        return hash_equals(strtolower($m[1]), (string) hash_file('sha256', $file));
    }

    /**
     * Downloads, verifies and unpacks the binary for $target into $cacheDir/$version,
     * unless it's already there. Returns its path. Nothing is left behind on failure.
     *
     * @param callable(string): string $fetch Returns the body at a URL, or throws.
     */
    public static function install(string $version, string $target, string $cacheDir, callable $fetch): string
    {
        $name = str_contains($target, 'windows') ? 'blade.exe' : 'blade';
        $finalDir = $cacheDir . DIRECTORY_SEPARATOR . $version;
        $final = $finalDir . DIRECTORY_SEPARATOR . $name;
        if (is_file($final)) {
            return $final;
        }

        $asset = self::asset($target);
        $url = self::url($version, $asset);
        $temp = $cacheDir . DIRECTORY_SEPARATOR . '.tmp-' . bin2hex(random_bytes(6));
        self::makeDir($temp);
        try {
            $archive = $temp . DIRECTORY_SEPARATOR . $asset;
            self::write($archive, $fetch($url));
            if (!self::verify($archive, $fetch("{$url}.sha256"))) {
                throw new RuntimeException("checksum mismatch for {$url}; the download may be corrupt, so try again");
            }

            $unpacked = $temp . DIRECTORY_SEPARATOR . 'unpacked';
            self::unpack($archive, $unpacked);
            $found = self::find($unpacked, $name);
            if ($found === null) {
                throw new RuntimeException("{$url} does not contain {$name}");
            }
            chmod($found, 0755);
            self::makeDir($finalDir);
            // Another process may have finished first; its binary is just as good.
            if (!@rename($found, $final) && !is_file($final)) {
                throw new RuntimeException("could not move the binary into {$finalDir}");
            }
            return $final;
        } finally {
            self::remove($temp);
        }
    }

    /** Downloads a URL over HTTPS, following redirects (GitHub release assets redirect). */
    public static function download(string $url): string
    {
        $context = stream_context_create(['http' => [
            'follow_location' => 1,
            'max_redirects' => 10,
            'timeout' => 60,
            'user_agent' => 'roderio/blade-rs composer launcher',
        ]]);
        $body = @file_get_contents($url, false, $context);
        if ($body === false) {
            $why = error_get_last()['message'] ?? 'unknown error';
            throw new RuntimeException("could not download {$url} ({$why})");
        }
        return $body;
    }

    /**
     * Runs `blade` with $argv's arguments and returns its exit code. Problems setting it
     * up are printed to $stderr and give exit code 2, like the CLI's own errors.
     *
     * @param resource|null $stderr
     * @param string|null $version '' detects the installed version; null means a dev install.
     */
    public static function run(array $argv, $stderr = null, ?string $version = ''): int
    {
        $stderr ??= STDERR;
        try {
            $binary = self::binaryPath($version === '' ? self::version() : $version);
            $process = proc_open([$binary, ...array_slice($argv, 1)], [0 => STDIN, 1 => STDOUT, 2 => STDERR], $pipes);
            if (!is_resource($process)) {
                throw new RuntimeException("could not start {$binary}");
            }
            return proc_close($process);
        } catch (Throwable $e) {
            fwrite($stderr, "blade: {$e->getMessage()}\n");
            return 2;
        }
    }

    private static function binaryPath(?string $version): string
    {
        $own = getenv('BLADE_BINARY');
        if (is_string($own) && $own !== '') {
            return $own;
        }
        if ($version === null) {
            throw new RuntimeException(
                "this copy of " . self::PACKAGE . " isn't a tagged release, so there's no prebuilt binary to download. "
                . "Require a tagged release (composer require --dev " . self::PACKAGE . ":^0.1), "
                . "or set BLADE_BINARY to the path of a blade binary."
            );
        }
        $musl = self::isMusl();
        $target = self::target(PHP_OS_FAMILY, php_uname('m'), $musl);
        if ($target === null) {
            throw new RuntimeException(
                'there is no prebuilt binary for ' . PHP_OS_FAMILY . ' ' . php_uname('m') . ($musl ? ' (musl)' : '')
                . '. Install one with `cargo install blade-cli` and set BLADE_BINARY to its path.'
            );
        }
        return self::install($version, $target, dirname(__DIR__) . DIRECTORY_SEPARATOR . '.cache', [self::class, 'download']);
    }

    /** Whether this is Linux with musl libc (Alpine): its dynamic loader is /lib/ld-musl-*. */
    private static function isMusl(): bool
    {
        return PHP_OS_FAMILY === 'Linux' && (glob('/lib/ld-musl-*') ?: []) !== [];
    }

    private static function unpack(string $archive, string $into): void
    {
        self::makeDir($into);
        if (str_ends_with($archive, '.zip')) {
            if (!class_exists(ZipArchive::class)) {
                throw new RuntimeException('unpacking the release needs the PHP zip extension');
            }
            $zip = new ZipArchive();
            if ($zip->open($archive) !== true || !$zip->extractTo($into)) {
                throw new RuntimeException("could not unpack {$archive}");
            }
            $zip->close();
            return;
        }
        (new PharData($archive))->extractTo($into, null, true);
    }

    private static function find(string $dir, string $name): ?string
    {
        $files = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($dir, FilesystemIterator::SKIP_DOTS));
        foreach ($files as $file) {
            if ($file->isFile() && $file->getFilename() === $name) {
                return $file->getPathname();
            }
        }
        return null;
    }

    private static function makeDir(string $dir): void
    {
        if (!is_dir($dir) && !@mkdir($dir, 0777, true) && !is_dir($dir)) {
            throw new RuntimeException(
                "could not create {$dir}. If vendor/ is read-only here, "
                . 'set BLADE_BINARY to the path of a blade binary instead.'
            );
        }
    }

    private static function remove(string $path): void
    {
        if (!file_exists($path)) {
            return;
        }
        if (is_file($path) || is_link($path)) {
            unlink($path);
            return;
        }
        $items = new RecursiveIteratorIterator(
            new RecursiveDirectoryIterator($path, FilesystemIterator::SKIP_DOTS),
            RecursiveIteratorIterator::CHILD_FIRST
        );
        foreach ($items as $item) {
            $item->isDir() ? rmdir($item->getPathname()) : unlink($item->getPathname());
        }
        rmdir($path);
    }
}
