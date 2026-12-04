<form method="POST" action="/profile" class="space-y-6 rounded-lg border border-gray-200 bg-white p-6 shadow-sm dark:border-gray-700 dark:bg-gray-800">
<input type="checkbox" name="remember" id="remember" class="rounded border-gray-300 text-indigo-600 shadow-sm focus:ring-indigo-500" @checked($user->admin)>
<input type="text" name="name" value="{{ $user->name }}" class="mt-1 block w-full rounded-md border-gray-300 shadow-sm focus:border-indigo-500" required>
<input
type="email"
   name="email"
         disabled
/>
<button type="submit" @class(['btn', 'btn-primary' => $user->admin])>Save</button>
</form>
