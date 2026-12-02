<x-layouts.app :title="$user->name">
    <h1>{{ $user->name }}</h1>

    @if ($user->bio)
        <div class="bio">{!! $user->bio !!}</div>

    <form method="PUT" action="{{ route('profile.update') }}">
        @csrf
        <input name="name" value="{{ old('name', $user->name) }}">
        <button>Save</button>
    </form>
</x-layouts.app>
