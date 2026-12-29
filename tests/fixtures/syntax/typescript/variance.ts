// Variance annotations, TypeScript 4.7.
function before() {}

interface State<in out T> {
  value: T;
}

function after() {}
