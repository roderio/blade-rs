<p><span>a</span>@if(true)
<span>b</span>
@endif
</p>
<p>
@foreach([1,2] as $i)
<span>{{ $i }}</span>@if(!$loop->last),@endif
@endforeach
</p>
<div>
<button>
<span>x</span>@php($a = 1)
Save
</button>
</div>
<p>
@foreach ([1, 2] as $b)
<b>{{ $b }}</b>@endforeach
</p>
<p>
@if (true)
<i>yes</i>
@else
<i>no</i>
@endif
</p>
<p><em>a</em>@if (false)
<em>b</em>
@else
<em>c</em>
@endif
</p>
