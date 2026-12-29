// Type arguments on tagged templates.
function before() {}

const rows = sql<Row>`select 1`;

function after() {}
