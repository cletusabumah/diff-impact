# Nested quotes in f-strings, Python 3.12.
def before():
    pass


def show(row):
    return f"{row["name"]!r:>{row["width"]}}"


def after():
    pass
