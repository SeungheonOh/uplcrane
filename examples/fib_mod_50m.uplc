(program 1.1.0
  [(lam z
    [[[[z (lam self (lam n (lam a (lam b
      (force [(force (builtin ifThenElse))
        [(builtin equalsInteger) n (con integer 0)]
        (delay a)
        (delay [(lam s
          [[[self [(builtin subtractInteger) n (con integer 1)]]
            b]
           (force [(force (builtin ifThenElse))
             [(builtin lessThanEqualsInteger) (con integer 1000000007) s]
             (delay [(builtin subtractInteger) s (con integer 1000000007)])
             (delay s)])])
          [(builtin addInteger) a b]])])))))]
      (con integer 50000000)]
     (con integer 0)]
    (con integer 1)])
   (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])])
