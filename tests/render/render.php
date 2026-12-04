<?php

// The formatter's render check (see docs/how-it-works/06-formatter.md).
//
// Copies the fixtures twice, formats one copy with `blade fmt`, renders every fixture
// from both copies with Laravel's Blade engine, and compares the HTML. Outside
// <pre>, <textarea>, <script> and <style>, runs of whitespace count as one space
// (that's how browsers render them); inside those, the HTML must match exactly.
//
// Usage: php tests/render/render.php path/to/blade[.exe]
// Needs `composer install --working-dir tests/render` first.

declare(strict_types=1);

require __DIR__ . '/vendor/autoload.php';

use Illuminate\Container\Container;
use Illuminate\Events\Dispatcher;
use Illuminate\Filesystem\Filesystem;
use Illuminate\View\Compilers\BladeCompiler;
use Illuminate\View\Engines\CompilerEngine;
use Illuminate\View\Engines\EngineResolver;
use Illuminate\View\Factory;
use Illuminate\View\FileViewFinder;

$blade = isset($argv[1]) ? realpath($argv[1]) : false;
if ($blade === false || !is_file($blade)) {
    fwrite(STDERR, "usage: php render.php path/to/blade\n");
    exit(2);
}

$fixtures = __DIR__ . '/fixtures';
$work = sys_get_temp_dir() . DIRECTORY_SEPARATOR . 'blade-render-' . bin2hex(random_bytes(4));
foreach (['before', 'after', 'cache-before', 'cache-after'] as $dir) {
    mkdir("$work/$dir", 0777, true);
}
foreach (glob("$fixtures/*.blade.php") as $file) {
    copy($file, "$work/before/" . basename($file));
    copy($file, "$work/after/" . basename($file));
}

// Format one copy.
$process = proc_open([$blade, 'fmt', "$work/after"], [1 => ['pipe', 'w'], 2 => ['pipe', 'w']], $pipes);
$summary = stream_get_contents($pipes[1]);
$errors = stream_get_contents($pipes[2]);
if (proc_close($process) !== 0 || $errors !== '') {
    fwrite(STDERR, "blade fmt failed:\n$summary$errors");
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
    return $factory->make($view, $data)->render();
}

/**
 * Whitespace runs become one space, except inside pre-like elements, and whitespace
 * just before a tag's `>` is dropped: browsers build the same elements either way.
 */
function normalize(string $html): string
{
    $parts = preg_split('#(<(pre|textarea|script|style)\b.*?</\2>)#is', $html, -1, PREG_SPLIT_DELIM_CAPTURE);
    $out = '';
    for ($i = 0; $i < count($parts); $i++) {
        if ($i % 3 === 1) {
            $out .= $parts[$i];  // a pre-like element, exactly
            $i++;                // skip the captured tag name
        } else {
            $collapsed = preg_replace('/[ \t\r\n\f]+/', ' ', $parts[$i]);
            // Inside a tag, whitespace before `>` or `/>` doesn't change the element.
            $out .= preg_replace_callback(
                '#<[a-zA-Z][^<>]*>#',
                fn ($m) => preg_replace('#\s+(/?)>$#', '$1>', $m[0]),
                $collapsed
            );
        }
    }
    return $out;
}

$data = require "$fixtures/data.php";
$failed = 0;
$changed = 0;
foreach (glob("$fixtures/*.blade.php") as $file) {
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
echo "$changed of ", count(glob("$fixtures/*.blade.php")), " fixtures were changed by the formatter; ";
echo $failed === 0 ? "all render the same\n" : "$failed render differently\n";
exit($failed === 0 && $changed > 0 ? 0 : 1);
