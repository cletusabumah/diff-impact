// JSX with type arguments.
function before() {}

const App = () => (
  <>
    <List<string> items={["a"]} render={(x) => <b key={x}>{x}</b>} />
  </>
);

function after() {}
