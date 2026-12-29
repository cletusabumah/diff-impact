// Constraints on infer, TypeScript 4.7.
function before() {}

type First<T> = T extends [infer S extends string, ...unknown[]] ? S : never;

function after() {}
