// await using declarations, TypeScript 5.2.
function before() {}

async function work() {
  await using handle = open();
  return handle;
}

function after() {}
