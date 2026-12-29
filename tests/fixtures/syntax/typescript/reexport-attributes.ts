// Import attributes on re-exports, TypeScript 5.3.
function before() {}

export { default as data } from "./data.json" with { type: "json" };

function after() {}
