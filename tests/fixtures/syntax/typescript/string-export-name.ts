// Arbitrary module namespace names, TypeScript 5.6.
function before() {}

const value = 1;
export { value as "some value" };

function after() {}
