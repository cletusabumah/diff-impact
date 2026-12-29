// Type-only import and export specifiers, TypeScript 4.5.
function before() {}

import { type A, b } from "./m.js";
export { type A, b };

function after() {}
