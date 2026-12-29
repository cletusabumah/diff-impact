// Class static blocks, private names, optional chaining, nullish assignment.
function before() {}

class Counter {
  static #count = 0;
  static {
    Counter.#count ??= 1;
  }
  has(other: object) {
    return #count in other && other?.toString?.()!;
  }
}

function after() {}
