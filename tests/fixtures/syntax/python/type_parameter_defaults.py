# Type parameter defaults, Python 3.13.
def before():
    pass


class Box[T = int]:
    pass


def after():
    pass
