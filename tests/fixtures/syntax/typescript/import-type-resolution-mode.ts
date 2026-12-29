// resolution-mode on import type, TypeScript 5.3.
function before() {}

import type { A } from "m" with { "resolution-mode": "import" };

function after() {}
