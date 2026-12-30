"""Check the experiment through its generated module, without approving product rules."""

import unittest

from generated.BindingCoverage import check
from provenance_coverage import project


class BindingCoverageTest(unittest.TestCase):
    def setUp(self):
        self.data = dict(
            known={"none", "code", "test", "both", "draft", "old"},
            active={"none", "code", "test", "both"},
            inactive={"old"},
            implemented={"code", "both", "old"},
            verified={"test", "both", "draft", "external"},
            unimplemented={"none", "test"},
            unverified={"none", "code"},
            inactiveBindings={"old"},
            unknownBindings={"external"},
        )

    def test_independent_gaps_and_lifecycle(self):
        self.assertEqual(check(self.data), [])

    def test_equal_counts_cannot_hide_the_wrong_rule(self):
        self.data["unverified"] = {"none", "test"}
        self.assertEqual(check(self.data), [
            ("verification", "missing", "code"),
            ("verification", "unexpected", "test"),
        ])

    def test_removing_the_last_binding_eliminates_the_inactive_finding(self):
        self.data["implemented"].remove("old")
        self.assertEqual(check(self.data), [("lifecycle", "unexpected", "old")])

    def test_an_unobserved_set_is_not_an_empty_set(self):
        del self.data["verified"]
        with self.assertRaisesRegex(KeyError, "verified"):
            check(self.data)

    def test_projection_counts_identities_and_keeps_findings_independent(self):
        rules = {"first": "active", "second": "active", "past": "archived"}
        report = {
            "bindings": [
                {"rule_id": "first", "verification": None},
                {"rule_id": "past", "verification": "examples"},
            ],
            "annotations": [
                {"rule_id": "second", "verification": "proof"},
                {"rule_id": "second", "verification": "examples"},
            ],
            "warnings": [
                {"rule_id": "first", "message": "active rule `first` has no implementation"},
                {"rule_id": "first", "message": "active rule `first` has no verification"},
                {"rule_id": "past", "message": "marker cites rule `past` with status `archived`"},
            ],
        }
        self.assertEqual(check(project(rules, report)), [
            ("implementation", "missing", "second"),
            ("implementation", "unexpected", "first"),
        ])

    def test_incomplete_binding_evidence_fails_instead_of_showing_no_gaps(self):
        with self.assertRaises(KeyError):
            project({"a": "active"}, {"annotations": [], "warnings": []})


if __name__ == "__main__":
    unittest.main()
