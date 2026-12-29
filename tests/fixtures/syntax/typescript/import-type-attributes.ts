// Import attributes on import types, TypeScript 5.3.
function before() {}

type A = import("m", { with: { "resolution-mode": "import" } }).A;

function after() {}
