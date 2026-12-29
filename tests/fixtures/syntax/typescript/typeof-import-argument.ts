// typeof import as a type argument.
function before() {}

const actual = load<typeof import("./m.js")>("./m.js");

function after() {}
