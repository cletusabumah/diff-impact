// Decorators, TypeScript 5.0.
function before() {}

@logged
export class Service {
  @bound
  run(): void {}
}
declare const logged: any, bound: any;

function after() {}
