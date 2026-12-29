// satisfies operator, TypeScript 4.9.
function before() {}

const palette = { red: [255, 0, 0] } satisfies Record<string, number[]>;

function after() {}
