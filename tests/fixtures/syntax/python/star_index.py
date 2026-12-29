# Unpacking in subscripts, Python 3.11.
def before():
    pass


def call(*args: *Ts) -> Array[*Ts]:
    return table[*args]


def after():
    pass
