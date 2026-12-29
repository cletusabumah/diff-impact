// using declarations, ECMAScript explicit resource management.
function before() {}

function work() {
  using handle = open();
  return handle;
}

function after() {}
