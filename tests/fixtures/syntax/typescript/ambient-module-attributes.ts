// Attributes on ambient modules, TypeScript 7.1.
function before() {}

declare module "*" with { type: "text" } {
  const content: string;
  export default content;
}

function after() {}
