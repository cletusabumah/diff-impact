// const type parameters, TypeScript 5.0.
function before() {}

function names<const T extends readonly string[]>(value: T): T {
  return value;
}

function after() {}
