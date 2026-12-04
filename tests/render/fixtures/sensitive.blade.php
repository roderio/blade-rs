<div>
<pre>
  keep   this
      exactly {{$user->name}}
</pre>
<textarea name="bio">@if($user->admin){{$user->name}}@endif
   indented   text
</textarea>
<script>
  const greeting = `Hello
      ${'world'}`;
</script>
<style>
   .a  {   color: red; }
</style>
<p class="whitespace-pre-line">
   line one
      line two
</p>
@verbatim
   {{ not blade }}
@endverbatim
@php
  $local = "a
     b";
@endphp
<span>{{$local}}</span>
<!--
   a comment   with   spaces
-->
</div>
