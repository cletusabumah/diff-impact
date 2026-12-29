# Structural pattern matching, Python 3.10.
def before():
    pass


def handle(event):
    match event:
        case {"kind": "click", **rest} if rest:
            return rest
        case Point(x=0) | None:
            return None


def after():
    pass
