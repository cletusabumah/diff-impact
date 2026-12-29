# Exception groups, Python 3.11.
def before():
    pass


def guard():
    try:
        run()
    except* ValueError as group:
        log(group)


def after():
    pass
