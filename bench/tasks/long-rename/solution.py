import glob
import re

INVERTED = {"True": "", "False": ", fresh=True", "flag": ", fresh=not flag", "not flag": ", fresh=flag"}


def convert(found):
    call, args = found[1], [part.strip() for part in found[2].split(",") if part.strip()]
    account = next(a.split("=")[-1] for a in args if "cache" not in a and a not in INVERTED)
    cache = next((a.replace("cache=", "") for a in args if "cache" in a or a in INVERTED), "True")
    return f"{call}{account}{INVERTED[cache]})"


path = "shop/core/users.py"
text = open(path).read().replace("def load_user(user_id, cache=True):", "def get_account(account_id, *, fresh=False):")
text = text.replace("from the cache unless `cache` is false", "from the cache unless `fresh` is true")
text = text.replace('{"id": user_id, "source": "cache" if cache else "database"}', '{"id": account_id, "source": "database" if fresh else "cache"}')
open(path, "w").write(text)
for path in glob.glob("shop/*/part_*.py"):
    text = open(path).read()
    names = []
    if "from shop.core.users import load_user as fetch" in text:
        names.append("fetch")
    if re.search(r"from shop.core.users import load_user$", text, re.M):
        names.append("load_user")
    names += [name + ".load_user" for name in re.findall(r"from shop.core import (?:tools, )?(users)$", text, re.M)]
    names += [name + ".load_user" for name in re.findall(r"shop.core(?: import users|.users) as (accounts|people)$", text, re.M)]
    names += ["shop.core.users.load_user"] if re.search(r"^import shop.core.users$", text, re.M) else []
    for name in names:
        text = re.sub(rf"(?<![\w.])({re.escape(name)}\()([^)]*)\)", convert, text)
        text = re.sub(rf"(tools\.apply\({re.escape(name)}, )([^)]*)\)", convert, text)
        text = re.sub(rf"(?<![\w.]){re.escape(name)}\b(?=[(,])", name.replace("load_user", "get_account"), text)
    text = re.sub(r"(getattr\(users, \"load_user\"\)\()([^)]*)\)", convert, text).replace('getattr(users, "load_user")', 'getattr(users, "get_account")')
    text = text.replace("from shop.core.users import load_user", "from shop.core.users import get_account")
    open(path, "w").write(text)
