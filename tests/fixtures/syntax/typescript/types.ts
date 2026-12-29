// Enums, namespaces, abstract classes, mapped and template literal types.
function before() {}

const enum Level {
  Low = 1,
}
namespace Outer.Inner {
  export const x = 1;
}
abstract class Base<T> implements Runnable {
  protected abstract run(value: T): Promise<void>;
}
type Keys<T> = { readonly [K in keyof T as `get${string & K}`]?: () => T[K] };

function after() {}
