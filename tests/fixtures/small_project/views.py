import models


def render_user(user):
    assert isinstance(user, models.User)
    return f"<{user.name}>"
