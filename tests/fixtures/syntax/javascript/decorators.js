// Decorators, ECMAScript proposal.
function before() {}

@logged
class Service {
  @bound
  run() {}
}

function after() {}
