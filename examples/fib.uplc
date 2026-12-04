(program 1.1.0
  [(lam z
    [[z (lam self (lam n
      (force [(force (builtin ifThenElse))
        [(builtin lessThanEqualsInteger) n (con integer 1)]
        (delay n)
        (delay [(builtin addInteger)
          [self [(builtin subtractInteger) n (con integer 1)]]
          [self [(builtin subtractInteger) n (con integer 2)]]])])))]
     (con integer 20)])
   (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])
