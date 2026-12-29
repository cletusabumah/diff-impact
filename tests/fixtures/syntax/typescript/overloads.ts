// Overloads, assertion functions and type predicates.
function before() {}

function parse(value: string): number;
function parse(value: number): string;
function parse(value: any): any {
  return value;
}
function assertText(value: unknown): asserts value is string {}

function after() {}
