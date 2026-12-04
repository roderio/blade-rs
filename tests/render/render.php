<?php

// The formatter's render check (see docs/how-it-works/06-formatter.md).
//
// Copies the fixtures twice, formats one copy with `blade fmt`, renders every
// top-level fixture from both copies with Laravel's Blade engine (components
// included), and compares the HTML the way a browser would see it:
//   - <pre>, <textarea>, <script>, <style> and elements styled `whitespace-pre*`,
//     `whitespace-break-spaces` or `white-space` must match exactly;
//   - attribute values must match exactly;
//   - elsewhere, a run of whitespace counts as one space, and whitespace just before a
//     tag's `>` is ignored. Whether there is whitespace still has to match.
//
// Usage: php tests/render/render.php path/to/blade[.exe]
// Needs `composer install --working-dir tests/render` first.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use Illuminate\Container\Container;
use Illuminate\Contracts\Foundation\Application;
use Illuminate\Contracts\View\Factory as FactoryContract;
use Illuminate\Events\Dispatcher;
use Illuminate\Filesystem\Filesystem;
use Illuminate\View\Compilers\BladeCompiler;
use Illuminate\View\Engines\CompilerEngine;
use Illuminate\View\Engines\EngineResolver;
use Illuminate\View\Factory;
use Illuminate\View\FileViewFinder;

$blade = isset($argv[1]) ? realpath($argv[1]) : false;
if ($blade === false || !is_file($blade)) {
    fwrite(STDERR, "usage: php render.php path/to/blade (a native path, not /c/...)\n");
    exit(2);
}

$fixtures = __DIR__ . '/fixtures';
$work = sys_get_temp_dir() . DIRECTORY_SEPARATOR . 'blade-render-' . bin2hex(random_bytes(4));
$files = new Filesystem();
foreach (['cache-before', 'cache-after'] as $dir) {
    mkdir("$work/$dir", 0777, true);
}
$files->copyDirectory($fixtures, "$work/before");
$files->copyDirectory($fixtures, "$work/after");

// Format one copy.
$process = proc_open([$blade, 'fmt', "$work/after"], [1 => ['pipe', 'w'], 2 => ['pipe', 'w']], $pipes);
$summary = stream_get_contents($pipes[1]);
$errors = stream_get_contents($pipes[2]);
if (proc_close($process) !== 0 || $errors !== '') {
    fwrite(STDERR, "blade fmt failed:\n$summary$errors");
    $files->deleteDirectory($work);
    exit(1);
}
echo trim($summary), "\n";

function render(string $dir, string $cache, string $view, array $data): string
{
    $container = new Container();
    Container::setInstance($container);
    $files = new Filesystem();
    $compiler = new BladeCompiler($files, $cache);
    $engines = new EngineResolver();
    $engines->register('blade', fn () => new CompilerEngine($compiler, $files));
    $factory = new Factory($engines, new FileViewFinder($files, [$dir]), new Dispatcher($container));
    $factory->setContainer($container);
    // What anonymous components (<x-icon />) need from an application.
    $container->instance(FactoryContract::class, $factory);
    $container->alias(FactoryContract::class, 'view');
    $container->instance(Application::class, new class {
        public function getNamespace(): string
        {
            return 'App\\';
        }
    });
    return $factory->make($view, $data)->render();
}

/** The HTML as a browser would compare it (see the comment at the top). */
function normalize(string $html): string
{
    $kept = [];
    $keep = function (string $s) use (&$kept): string {
        $kept[] = $s;
        return "\x00" . (count($kept) - 1) . "\x00";
    };
    // Whitespace-sensitive elements, exactly.
    $html = preg_replace_callback(
        '#<(pre|textarea|script|style)\b.*?</\1>#is',
        fn ($m) => $keep($m[0]),
        $html
    );
    $html = preg_replace_callback(
        '#<([a-zA-Z][\w:.-]*)\b[^>]*(?:whitespace-pre|whitespace-break-spaces|white-space)[^>]*>.*?</\1>#is',
        fn ($m) => $keep($m[0]),
        $html
    );
    // Tags: attribute values exactly; whitespace between attributes collapsed; none
    // before `>`.
    $html = preg_replace_callback('#<[a-zA-Z][^<>]*>#', function ($m) use ($keep) {
        $parts = preg_split('/("[^"]*"|\'[^\']*\')/', $m[0], -1, PREG_SPLIT_DELIM_CAPTURE);
        $tag = '';
        foreach ($parts as $i => $part) {
            $tag .= $i % 2 === 1 ? $part : preg_replace('/[ \t\r\n\f]+/', ' ', $part);
        }
        return $keep(preg_replace('#\s+(/?)>$#', '$1>', $tag));
    }, $html);
    $html = preg_replace('/[ \t\r\n\f]+/', ' ', $html);
    // Put the kept pieces back (tags may contain kept elements, so repeat).
    do {
        $before = $html;
        $html = preg_replace_callback("/\x00(\d+)\x00/", fn ($m) => $kept[(int) $m[1]], $html);
    } while ($html !== $before);
    return $html;
}

$data = require "$fixtures/data.php";
$failed = 0;
$changed = 0;
$names = glob("$fixtures/*.blade.php");
foreach ($names as $file) {
    $name = basename($file, '.blade.php');
    if (file_get_contents("$work/before/$name.blade.php") !== file_get_contents("$work/after/$name.blade.php")) {
        $changed++;
    }
    $before = render("$work/before", "$work/cache-before", $name, $data);
    $after = render("$work/after", "$work/cache-after", $name, $data);
    if (normalize($before) === normalize($after)) {
        echo "ok   $name\n";
    } else {
        $failed++;
        echo "FAIL $name\n--- before\n$before\n--- after\n$after\n";
    }
}
$files->deleteDirectory($work);
echo "$changed of ", count($names), " fixtures were changed by the formatter; ";
echo $failed === 0 ? "all render the same\n" : "$failed render differently\n";
exit($failed === 0 && $changed > 0 ? 0 : 1);
