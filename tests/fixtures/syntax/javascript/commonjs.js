// CommonJS.
function before() {}

const { a, b: c } = require("./m");
module.exports = { a, c };
exports.d = a;

function after() {}
