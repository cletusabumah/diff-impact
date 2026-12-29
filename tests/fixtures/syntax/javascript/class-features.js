// Class fields, private methods and static blocks.
function before() {}

class Counter {
  static #count = 0;
  static {
    Counter.#count ??= 1;
  }
  #bump() {}
}

function after() {}
