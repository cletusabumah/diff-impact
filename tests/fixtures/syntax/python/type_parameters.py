# Type parameters and type aliases, Python 3.12.
def before():
    pass


type Pair[T] = tuple[T, T]


class Box[T: int]:
    def get[**P, R](self, call: Callable[P, R]) -> R:
        return call()


def after():
    pass
