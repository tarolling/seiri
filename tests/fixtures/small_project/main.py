import models
import pkg.helpers


def main():
    return pkg.helpers.greet(models.User("seiri"))
