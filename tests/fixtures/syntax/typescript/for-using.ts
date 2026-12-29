// using in for-of, TypeScript 5.2.
function before() {}

function work() {
  for (using handle of handles) {
    handle.run();
  }
}

function after() {}
