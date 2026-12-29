# Async functions, decorator expressions and assignment expressions.
def before():
    pass


@routes[0].get("/items")
async def items(session=Depends(get_session), /, *, limit: int = 10):
    async with session as s:
        if (rows := await s.all(limit)) is not None:
            return [row async for row in rows]


def after():
    pass
