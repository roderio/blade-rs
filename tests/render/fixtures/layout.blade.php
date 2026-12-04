<!DOCTYPE html>
<html>
<head>
<title>@yield('title', 'Default')</title>
</head>
<body>
<header>@include('partial', ['label' => 'Header'])</header>
<main>
@yield('content')
</main>
@stack('scripts')
</body>
</html>
