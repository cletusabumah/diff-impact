# except without parentheses, Python 3.14.
def before():
    pass


def guard():
    try:
        run()
    except ValueError, TypeError:
        pass


def after():
    pass
