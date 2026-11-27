# AUTOFILE
# Key: rust.crate-release-checkpoint
# Generated file. Update through the repository template.
"""Track completed releases with one Git branch, independent of expiring CI history."""

from functools import cache
import json
import os
import subprocess
from urllib.error import HTTPError
from urllib.request import Request, urlopen


BRANCH = 'automation/crate-release'


def is_ancestor(older, newer):
    result = subprocess.run(['git', 'merge-base', '--is-ancestor', older, newer])
    if result.returncode not in (0, 1):
        raise RuntimeError('Cannot compare release checkpoint history')
    return result.returncode == 0


def read():
    # Planning checks out all history and remote branches, including this marker.
    result = subprocess.run(['git', 'rev-parse', '--verify', '--quiet',
                             f'refs/remotes/origin/{BRANCH}'], capture_output=True, text=True)
    if result.returncode == 1:
        return None
    result.check_returncode()
    return result.stdout.strip()


@cache
def github_token():
    # Keep the read credential in this process, out of Cargo subprocess environments.
    return os.environ.pop('GH_TOKEN')


def api(method, path, data=None, missing=False):
    url = f"{os.environ['GITHUB_API_URL']}/repos/{os.environ['GITHUB_REPOSITORY']}/git/{path}"
    request = Request(url, method=method,
                      data=json.dumps(data).encode() if data is not None else None,
                      headers={'Authorization': f"Bearer {github_token()}",
                               'Accept': 'application/vnd.github+json',
                               'Content-Type': 'application/json'})
    try:
        with urlopen(request, timeout=60) as response:
            return json.load(response)
    except HTTPError as error:
        if missing and error.code == 404:
            return None
        raise


def can_publish(revision, planned_checkpoint):
    """Recheck under the publication lock; superseded source must not start publishing."""
    head = api('GET', f"ref/heads/{os.environ['GITHUB_REF_NAME']}")['object']['sha']
    if head != revision:
        print('::warning::Release superseded by the current default branch. '
              'Run CI on that branch to complete outstanding work if it has no active run.')
        return False
    marker = api('GET', f'ref/heads/{BRANCH}', missing=True)
    current = marker['object']['sha'] if marker else None
    if current == revision:
        print('This commit has already been fully released.')
        return False
    if current and not is_ancestor(current, revision):
        raise ValueError('Release checkpoint would move backward or cross rewritten history')
    if planned_checkpoint and (not current or not is_ancestor(planned_checkpoint, current)):
        raise ValueError('Release checkpoint was removed or moved backward; replan before publishing')
    return True
