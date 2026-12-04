@extends('layout')

@section('title', 'Page')

@section('content')
<div class="page">
<h1>{{$user->name}}</h1>
@if($user->admin)
<p>Admin</p>
@elseif($user->editor)
<p>Editor</p>
@else
<p>Reader</p>
@endif
</div>
@endsection

@push('scripts')
<script>console.log('page');</script>
@endpush
