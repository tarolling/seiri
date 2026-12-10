import views


class User:
    def __init__(self, name):
        self.name = name

    def render(self):
        return views.render_user(self)
