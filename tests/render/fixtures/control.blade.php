<ul>
@foreach($items as $item)
<li class="{{ $loop->first ? 'first' : '' }}">{{$item}}</li>
@endforeach
</ul>
@forelse  ($empty as $x)
<p>{{ $x }}</p>
@empty
<p>Nothing here.</p>
@endforelse
@switch($count)
@case(1)
<span>one</span>
@break
@default
<span>many</span>
@endswitch
@isset($user)
<em>{{   $user->name   }}</em>
@endisset
@unless($user->admin)<b>not admin</b>@endunless
@for($i = 0; $i < 3; $i++)
<i>{{$i}}</i>
@endfor
